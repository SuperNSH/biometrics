use windows::{
    Security::Credentials::UI::{UserConsentVerifier, UserConsentVerifierAvailability},
    Win32::System::WinRT::{RO_INIT_MULTITHREADED, RoInitialize, RoUninitialize},
};

use super::robius::{off_engine, start_prompt};
use crate::{
    backend::{Backend, BackendFuture, PromptDone},
    error::{BiometricsError, ErrorKind},
    options::{AuthOptions, BiometricType},
};

pub(crate) struct NativeBackend;

struct ComGuard {
    should_uninit: bool,
}

impl ComGuard {
    fn new_multithreaded() -> Self {
        // SAFETY: Ok covers S_OK and S_FALSE, meaning this thread must call RoUninitialize; Err (such as RPC_E_CHANGED_MODE) means another caller owns COM.
        Self {
            should_uninit: unsafe { RoInitialize(RO_INIT_MULTITHREADED) }.is_ok(),
        }
    }
}

impl Drop for ComGuard {
    fn drop(&mut self) {
        if self.should_uninit {
            // SAFETY: paired with the RoInitialize that set `should_uninit`.
            unsafe { RoUninitialize() };
        }
    }
}

fn availability() -> Result<UserConsentVerifierAvailability, BiometricsError> {
    let _com = ComGuard::new_multithreaded();
    let operation = UserConsentVerifier::CheckAvailabilityAsync().map_err(windows_error)?;
    operation.join().map_err(windows_error)
}

fn windows_error(error: windows::core::Error) -> BiometricsError {
    BiometricsError::new(ErrorKind::Backend).with_status(i64::from(error.code().0))
}

fn ready(availability: UserConsentVerifierAvailability) -> bool {
    availability == UserConsentVerifierAvailability::Available
}

impl Backend for NativeBackend {
    fn is_device_supported(&self) -> BackendFuture<'_, Result<bool, BiometricsError>> {
        Box::pin(async { off_engine(availability).await.and_then(|a| a.map(ready)) })
    }

    fn can_check_biometrics(&self) -> BackendFuture<'_, Result<bool, BiometricsError>> {
        Box::pin(async { off_engine(availability).await.and_then(|a| a.map(ready)) })
    }

    fn available_biometrics(
        &self,
    ) -> BackendFuture<'_, Result<Vec<BiometricType>, BiometricsError>> {
        Box::pin(async {
            let types = match off_engine(availability).await.and_then(|a| a.map(ready))? {
                true => vec![BiometricType::Strong],
                false => Vec::new(),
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
        start_prompt(reason, options, true, done)
    }

    fn cancel_prompt(&self) {}
}
