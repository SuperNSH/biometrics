use objc2_local_authentication::{LABiometryType, LAContext, LAPolicy};

use super::robius::{off_engine, start_prompt};
use crate::{
    backend::{Backend, BackendFuture, PromptDone},
    error::BiometricsError,
    options::{AuthOptions, BiometricType},
};

#[derive(Default)]
pub(crate) struct NativeBackend;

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
        start_prompt(reason, options, !options.biometric_only, done)
    }

    fn cancel_prompt(&self) {}
}
