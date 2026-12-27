use std::{
    sync::mpsc,
    time::{Duration, Instant},
};

use block2::RcBlock;
use objc2::{rc::Retained, runtime::Bool};
use objc2_foundation::{NSError, NSString};
use objc2_local_authentication::{LABiometryType, LAContext, LAPolicy};

use super::{
    codes,
    prompt::{Attempt, POLL, PROMPT_LIMIT, Prompts, Ticket, off_engine, sticky},
};
use crate::{
    backend::{Backend, BackendFuture, PromptDone},
    error::{BiometricsError, ErrorKind},
    options::{AuthOptions, BiometricType},
};

#[derive(Default)]
pub(crate) struct NativeBackend {
    prompts: Prompts,
}

fn can_evaluate(policy: LAPolicy) -> bool {
    let context = unsafe { LAContext::new() };
    unsafe { context.canEvaluatePolicy_error(policy) }.is_ok()
}

fn biometry() -> Option<LABiometryType> {
    let context = unsafe { LAContext::new() };
    unsafe { context.canEvaluatePolicy_error(LAPolicy::DeviceOwnerAuthenticationWithBiometrics) }
        .ok()
        .map(|_| unsafe { context.biometryType() })
}

#[derive(Clone)]
struct Request {
    reason: String,
    biometric_only: bool,
    fallback_title: Option<String>,
    cancel_title: Option<String>,
}

impl Request {
    fn context(&self) -> Retained<LAContext> {
        let context = unsafe { LAContext::new() };
        // why: an empty fallback title hides "Enter Password", which cannot pass a biometrics-only policy.
        let fallback = self
            .fallback_title
            .as_deref()
            .or(self.biometric_only.then_some(""));
        if let Some(title) = fallback {
            unsafe { context.setLocalizedFallbackTitle(Some(&NSString::from_str(title))) };
        }
        if let Some(title) = self.cancel_title.as_deref() {
            unsafe { context.setLocalizedCancelTitle(Some(&NSString::from_str(title))) };
        }
        context
    }

    fn policy(&self) -> LAPolicy {
        if self.biometric_only {
            LAPolicy::DeviceOwnerAuthenticationWithBiometrics
        } else {
            LAPolicy::DeviceOwnerAuthentication
        }
    }
}

fn evaluate(
    context: &LAContext,
    policy: LAPolicy,
    reason: &str,
) -> mpsc::Receiver<Result<(), isize>> {
    let (sender, receiver) = mpsc::channel();
    let reply = RcBlock::new(move |success: Bool, error: *mut NSError| {
        // SAFETY: the system passes either null or an error that lives for the length of the block.
        let code = unsafe { error.as_ref() }.map_or(-10, |error| error.code());
        let _ = sender.send(if success.as_bool() { Ok(()) } else { Err(code) });
    });
    // SAFETY: the block only holds a channel sender, which may be used from any thread.
    unsafe {
        context.evaluatePolicy_localizedReason_reply(policy, &NSString::from_str(reason), &reply)
    };
    receiver
}

fn attempt(ticket: &Ticket, request: &Request, deadline: Instant) -> Attempt {
    let context = request.context();
    let reply = evaluate(&context, request.policy(), &request.reason);
    loop {
        match reply.recv_timeout(POLL) {
            Ok(Ok(())) => return Attempt::Done(Ok(true)),
            Ok(Err(code)) => {
                return match codes::apple(code) {
                    Err(error) if codes::apple_interrupted(code) => Attempt::Interrupted(error),
                    answer => Attempt::Done(answer),
                };
            }
            Err(mpsc::RecvTimeoutError::Disconnected) => {
                return Attempt::Done(Err(BiometricsError::new(ErrorKind::Backend)));
            }
            Err(mpsc::RecvTimeoutError::Timeout) => {}
        }
        let kind = if ticket.is_cancelled() {
            ErrorKind::Cancelled
        } else if Instant::now() >= deadline {
            ErrorKind::Timeout
        } else {
            continue;
        };
        unsafe { context.invalidate() };
        let _ = reply.recv_timeout(Duration::from_secs(1));
        return Attempt::Done(Err(BiometricsError::new(kind)));
    }
}

#[cfg(target_os = "macos")]
fn open_enrollment_settings() {
    let _ = std::process::Command::new("/usr/bin/open")
        .arg("x-apple.systempreferences:com.apple.Touch-ID-Settings.extension")
        .status();
}

#[cfg(not(target_os = "macos"))]
fn open_enrollment_settings() {}

impl Backend for NativeBackend {
    fn is_device_supported(&self) -> BackendFuture<'_, Result<bool, BiometricsError>> {
        Box::pin(off_engine(|| {
            can_evaluate(LAPolicy::DeviceOwnerAuthentication)
        }))
    }

    fn can_check_biometrics(&self) -> BackendFuture<'_, Result<bool, BiometricsError>> {
        Box::pin(off_engine(|| {
            can_evaluate(LAPolicy::DeviceOwnerAuthenticationWithBiometrics)
        }))
    }

    fn available_biometrics(
        &self,
    ) -> BackendFuture<'_, Result<Vec<BiometricType>, BiometricsError>> {
        Box::pin(async {
            let kind = off_engine(biometry).await?;
            let types = if kind == Some(LABiometryType::FaceID) {
                vec![BiometricType::Face]
            } else if kind == Some(LABiometryType::TouchID) {
                vec![BiometricType::Fingerprint]
            } else if kind == Some(LABiometryType::OpticID) {
                vec![BiometricType::Iris]
            } else {
                Vec::new()
            };
            Ok::<_, BiometricsError>(types)
        })
    }

    fn start_prompt(
        &self,
        reason: &str,
        options: &AuthOptions,
        done: PromptDone,
    ) -> Result<(), BiometricsError> {
        let request = Request {
            reason: reason.to_owned(),
            biometric_only: options.biometric_only,
            fallback_title: options.fallback_title.clone(),
            cancel_title: options.cancel_title.clone(),
        };
        let resume = options.sticky_auth;
        let settings = options.use_error_dialogs;
        self.prompts.start(done, move |ticket| {
            let deadline = Instant::now() + PROMPT_LIMIT;
            let answer = sticky(
                ticket,
                resume,
                || true,
                || attempt(ticket, &request, deadline),
            );
            if settings && matches!(&answer, Err(error) if error.kind() == ErrorKind::NotEnrolled) {
                open_enrollment_settings();
            }
            answer
        })
    }

    fn cancel_prompt(&self) {
        self.prompts.cancel();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[ignore = "opens the system prompt; CI runs it by name"]
    fn invalidating_the_context_ends_the_evaluation() {
        let context = unsafe { LAContext::new() };
        let reply = evaluate(&context, LAPolicy::DeviceOwnerAuthentication, "Test");
        if let Ok(early) = reply.recv_timeout(Duration::from_secs(3)) {
            println!("the runner could not keep the prompt up: {early:?}");
            assert!(early.is_err(), "nobody authenticated");
            return;
        }
        unsafe { context.invalidate() };
        let closed = reply
            .recv_timeout(Duration::from_secs(10))
            .expect("invalidate answers the evaluation");
        println!("closed with {closed:?}");
        assert!(closed.is_err());
    }
}
