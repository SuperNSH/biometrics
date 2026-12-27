use std::{
    sync::{Arc, Mutex, MutexGuard, OnceLock, PoisonError},
    time::Duration,
};

use tokio::sync::oneshot;

use crate::{
    backend::{Backend, PromptDone},
    error::{BiometricsError, ErrorKind},
    options::{AuthOptions, BiometricType},
};

type Answer = Result<bool, BiometricsError>;

#[derive(Default)]
struct Gate {
    busy: Option<u64>,
    next_id: u64,
    waiting: Option<(u64, oneshot::Sender<Answer>)>,
}

struct Shared {
    backend: Arc<dyn Backend>,
    gate: Mutex<Gate>,
}

impl Shared {
    fn gate(&self) -> MutexGuard<'_, Gate> {
        self.gate.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

#[derive(Clone)]
pub struct LocalAuth {
    shared: Arc<Shared>,
}

impl LocalAuth {
    pub fn new() -> Self {
        static PLATFORM: OnceLock<LocalAuth> = OnceLock::new();
        PLATFORM
            .get_or_init(|| Self::from_arc(crate::platform::default_backend()))
            .clone()
    }

    pub fn with_backend(backend: impl Backend + 'static) -> Self {
        Self::from_arc(Arc::new(backend))
    }

    fn from_arc(backend: Arc<dyn Backend>) -> Self {
        Self {
            shared: Arc::new(Shared {
                backend,
                gate: Mutex::new(Gate::default()),
            }),
        }
    }

    pub async fn is_device_supported(&self) -> Result<bool, BiometricsError> {
        self.shared.backend.is_device_supported().await
    }

    pub async fn can_check_biometrics(&self) -> Result<bool, BiometricsError> {
        self.shared.backend.can_check_biometrics().await
    }

    pub async fn available_biometrics(&self) -> Result<Vec<BiometricType>, BiometricsError> {
        self.shared.backend.available_biometrics().await
    }

    pub async fn authenticate(
        &self,
        reason: &str,
        options: &AuthOptions,
    ) -> Result<bool, BiometricsError> {
        if reason.trim().is_empty() || options.timeout == Some(Duration::ZERO) {
            return Err(BiometricsError::new(ErrorKind::InvalidArgument));
        }
        let (sender, receiver) = oneshot::channel();
        let generation = {
            let mut gate = self.shared.gate();
            if gate.busy.is_some() {
                return Err(BiometricsError::new(ErrorKind::InProgress));
            }
            let generation = gate.next_id;
            gate.next_id += 1;
            gate.busy = Some(generation);
            gate.waiting = Some((generation, sender));
            generation
        };
        let shared = Arc::clone(&self.shared);
        let done: PromptDone = Box::new(move |answer| answered(&shared, generation, answer));
        if let Err(error) = self.shared.backend.start_prompt(reason, options, done) {
            let mut gate = self.shared.gate();
            gate.busy = None;
            gate.waiting = None;
            return Err(error);
        }
        let mut owner = Owner {
            shared: Arc::clone(&self.shared),
            generation,
            armed: true,
        };
        #[cfg(not(target_arch = "wasm32"))]
        let answer = match options.timeout {
            Some(timeout) => {
                tokio::select! {
                    answer = receiver => answer,
                    _ = tokio::time::sleep(timeout) => {
                        owner.armed = false;
                        if claim_timeout(&self.shared, generation) {
                            self.shared.backend.cancel_prompt();
                            release(&self.shared, generation);
                        }
                        Ok(Err(BiometricsError::new(ErrorKind::Timeout)))
                    }
                }
            }
            None => receiver.await,
        };
        #[cfg(target_arch = "wasm32")]
        let answer = receiver.await;
        owner.armed = false;
        answer.unwrap_or_else(|_| Err(BiometricsError::new(ErrorKind::Backend)))
    }

    pub async fn stop_authentication(&self) -> Result<bool, BiometricsError> {
        let (waiting, busy) = {
            let mut gate = self.shared.gate();
            (gate.waiting.take(), gate.busy.is_some())
        };
        if let Some((_, sender)) = waiting {
            let _ = sender.send(Err(BiometricsError::new(ErrorKind::Cancelled)));
        }
        if busy {
            self.shared.backend.cancel_prompt();
        }
        Ok(busy)
    }
}

impl Default for LocalAuth {
    fn default() -> Self {
        Self::new()
    }
}

fn answered(shared: &Shared, generation: u64, answer: Answer) {
    let waiting = {
        let mut gate = shared.gate();
        if gate.busy != Some(generation) {
            return;
        }
        gate.busy = None;
        gate.waiting.take()
    };
    if let Some((_, sender)) = waiting {
        let _ = sender.send(answer);
    }
}

#[cfg(not(target_arch = "wasm32"))]
fn claim_timeout(shared: &Shared, generation: u64) -> bool {
    let mut gate = shared.gate();
    if !matches!(&gate.waiting, Some((id, _)) if *id == generation) {
        return false;
    }
    gate.waiting = None;
    true
}

#[cfg(not(target_arch = "wasm32"))]
fn release(shared: &Shared, generation: u64) {
    let mut gate = shared.gate();
    if gate.busy == Some(generation) {
        gate.busy = None;
    }
}

struct Owner {
    shared: Arc<Shared>,
    generation: u64,
    armed: bool,
}

impl Drop for Owner {
    fn drop(&mut self) {
        if !self.armed {
            return;
        }
        let taken = self
            .shared
            .gate()
            .waiting
            .take_if(|(id, _)| *id == self.generation);
        if taken.is_some() {
            self.shared.backend.cancel_prompt();
        }
    }
}
