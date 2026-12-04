use std::{future::Future, pin::Pin};

use crate::{
    error::BiometricsError,
    options::{AuthOptions, BiometricType},
};

pub type BackendFuture<'a, T> = Pin<Box<dyn Future<Output = T> + 'a>>;

pub type PromptDone = Box<dyn FnOnce(Result<bool, BiometricsError>) + Send>;

pub trait Backend: Send + Sync {
    fn is_device_supported(&self) -> BackendFuture<'_, Result<bool, BiometricsError>>;

    fn can_check_biometrics(&self) -> BackendFuture<'_, Result<bool, BiometricsError>>;

    fn available_biometrics(
        &self,
    ) -> BackendFuture<'_, Result<Vec<BiometricType>, BiometricsError>>;

    fn start_prompt(
        &self,
        reason: &str,
        options: &AuthOptions,
        done: PromptDone,
    ) -> Result<(), BiometricsError>;

    fn cancel_prompt(&self);
}
