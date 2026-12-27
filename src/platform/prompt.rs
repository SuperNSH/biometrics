use std::{
    panic::{AssertUnwindSafe, catch_unwind},
    sync::{
        Arc, Condvar, Mutex, MutexGuard, PoisonError,
        atomic::{AtomicBool, Ordering},
    },
    thread,
    time::{Duration, Instant},
};

use crate::{
    backend::PromptDone,
    error::{BiometricsError, ErrorKind},
};

pub(crate) const PROMPT_LIMIT: Duration = Duration::from_secs(600);
pub(crate) const POLL: Duration = Duration::from_millis(100);
const CLOSE_WAIT: Duration = Duration::from_secs(2);
const RETRY: Duration = Duration::from_millis(500);

type Answer = Result<bool, BiometricsError>;

pub(crate) async fn off_engine<R: Send + 'static>(
    work: impl FnOnce() -> R + Send + 'static,
) -> Result<R, BiometricsError> {
    nsh_core::prelude::blocking(work)
        .await
        .map_err(|_| BiometricsError::new(ErrorKind::Backend))
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

pub(crate) struct Ticket {
    cancelled: AtomicBool,
    done: Mutex<Option<PromptDone>>,
}

impl Ticket {
    fn new(done: PromptDone) -> Self {
        Self {
            cancelled: AtomicBool::new(false),
            done: Mutex::new(Some(done)),
        }
    }

    pub(crate) fn is_cancelled(&self) -> bool {
        self.cancelled.load(Ordering::SeqCst)
    }

    fn finish(&self, answer: Answer) {
        let done = lock(&self.done).take();
        if let Some(done) = done {
            done(answer);
        }
    }

    fn cancel(&self) {
        self.cancelled.store(true, Ordering::SeqCst);
        self.finish(Err(BiometricsError::new(ErrorKind::Cancelled)));
    }
}

#[derive(Default)]
struct Screen {
    taken: Mutex<bool>,
    freed: Condvar,
}

struct Turn(Arc<Screen>);

impl Turn {
    fn take(screen: Arc<Screen>) -> Self {
        let taken = lock(&screen.taken);
        let (mut taken, _) = screen
            .freed
            .wait_timeout_while(taken, CLOSE_WAIT, |taken| *taken)
            .unwrap_or_else(PoisonError::into_inner);
        *taken = true;
        drop(taken);
        Self(screen)
    }
}

impl Drop for Turn {
    fn drop(&mut self) {
        *lock(&self.0.taken) = false;
        self.0.freed.notify_all();
    }
}

#[derive(Default)]
#[allow(dead_code)]
pub(crate) struct Prompts {
    current: Mutex<Option<Arc<Ticket>>>,
    screen: Arc<Screen>,
}

impl Prompts {
    pub(crate) fn start(
        &self,
        done: PromptDone,
        body: impl FnOnce(&Ticket) -> Answer + Send + 'static,
    ) -> Result<(), BiometricsError> {
        let ticket = Arc::new(Ticket::new(done));
        *lock(&self.current) = Some(Arc::clone(&ticket));
        let screen = Arc::clone(&self.screen);
        thread::Builder::new()
            .name("nsh-biometrics-prompt".to_owned())
            .spawn(move || {
                let _turn = Turn::take(screen);
                if ticket.is_cancelled() {
                    return;
                }
                let answer = catch_unwind(AssertUnwindSafe(|| body(&ticket)))
                    .unwrap_or_else(|_| Err(BiometricsError::new(ErrorKind::Backend)));
                ticket.finish(answer);
            })
            .map(drop)
            .map_err(|_| BiometricsError::new(ErrorKind::Backend))
    }

    pub(crate) fn cancel(&self) {
        let ticket = lock(&self.current).take();
        if let Some(ticket) = ticket {
            ticket.cancel();
        }
    }
}

#[allow(dead_code)]
pub(crate) enum Attempt {
    Done(Answer),
    Interrupted(BiometricsError),
}

#[allow(dead_code)]
pub(crate) fn sticky(
    ticket: &Ticket,
    sticky: bool,
    mut ready: impl FnMut() -> bool,
    mut attempt: impl FnMut() -> Attempt,
) -> Answer {
    let deadline = Instant::now() + PROMPT_LIMIT;
    loop {
        let interruption = match attempt() {
            Attempt::Done(answer) => return answer,
            Attempt::Interrupted(error) => error,
        };
        if !sticky {
            return Err(interruption);
        }
        loop {
            if ticket.is_cancelled() {
                return Err(BiometricsError::new(ErrorKind::Cancelled));
            }
            if Instant::now() >= deadline {
                return Err(interruption);
            }
            thread::sleep(RETRY);
            if ready() {
                break;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use std::sync::mpsc;

    use super::*;

    fn answers() -> (PromptDone, mpsc::Receiver<Answer>) {
        let (sender, receiver) = mpsc::channel();
        let done: PromptDone = Box::new(move |answer| {
            let _ = sender.send(answer);
        });
        (done, receiver)
    }

    fn kind(answer: Answer) -> Result<bool, ErrorKind> {
        answer.map_err(|error| error.kind())
    }

    const SOON: Duration = Duration::from_secs(5);

    #[test]
    fn a_cancel_answers_at_once_and_the_body_learns_of_it() {
        let prompts = Prompts::default();
        let (done, answer) = answers();
        let (closed, closing) = mpsc::channel();
        prompts
            .start(done, move |ticket| {
                while !ticket.is_cancelled() {
                    thread::sleep(Duration::from_millis(5));
                }
                let _ = closed.send(());
                Ok(true)
            })
            .unwrap();
        thread::sleep(Duration::from_millis(50));
        prompts.cancel();
        assert_eq!(
            kind(answer.recv_timeout(SOON).unwrap()),
            Err(ErrorKind::Cancelled)
        );
        closing.recv_timeout(SOON).unwrap();
        assert!(answer.recv_timeout(Duration::from_millis(100)).is_err());
    }

    #[test]
    fn the_next_prompt_waits_for_the_cancelled_one_to_close() {
        let prompts = Prompts::default();
        let open = Arc::new(AtomicBool::new(false));
        let (first, _first) = answers();
        let inside = Arc::clone(&open);
        prompts
            .start(first, move |ticket| {
                inside.store(true, Ordering::SeqCst);
                while !ticket.is_cancelled() {
                    thread::sleep(Duration::from_millis(5));
                }
                thread::sleep(Duration::from_millis(200));
                inside.store(false, Ordering::SeqCst);
                Ok(true)
            })
            .unwrap();
        while !open.load(Ordering::SeqCst) {
            thread::sleep(Duration::from_millis(5));
        }
        prompts.cancel();
        let (second, answer) = answers();
        prompts
            .start(second, move |_| Ok(!open.load(Ordering::SeqCst)))
            .unwrap();
        assert_eq!(kind(answer.recv_timeout(SOON).unwrap()), Ok(true));
    }

    #[test]
    fn a_body_that_panics_is_a_backend_error() {
        let prompts = Prompts::default();
        let (done, answer) = answers();
        prompts.start(done, |_| panic!("boom")).unwrap();
        assert_eq!(
            kind(answer.recv_timeout(SOON).unwrap()),
            Err(ErrorKind::Backend)
        );
    }

    #[test]
    fn a_sticky_prompt_starts_again_after_an_interruption() {
        let ticket = Ticket::new(Box::new(|_| {}));
        let interrupted = BiometricsError::new(ErrorKind::Cancelled);
        let mut attempts = 0;
        let answer = sticky(
            &ticket,
            true,
            || true,
            || {
                attempts += 1;
                if attempts == 1 {
                    Attempt::Interrupted(interrupted.clone())
                } else {
                    Attempt::Done(Ok(true))
                }
            },
        );
        assert_eq!(kind(answer), Ok(true));
        assert_eq!(attempts, 2);

        let mut attempts = 0;
        let answer = sticky(
            &ticket,
            false,
            || true,
            || {
                attempts += 1;
                Attempt::Interrupted(interrupted.clone())
            },
        );
        assert_eq!(kind(answer), Err(ErrorKind::Cancelled));
        assert_eq!(attempts, 1);
    }
}
