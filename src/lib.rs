mod auth;
mod availability;
mod backend;
mod error;
mod fake;
mod native;
mod options;
mod platform;

use nsh_core::prelude::*;

pub use auth::LocalAuth;
pub use availability::{
    Availability, AvailabilityState, BiometricAvailability, use_biometric_availability,
    use_biometric_availability_for,
};
pub use backend::{Backend, BackendFuture, PromptDone};
pub use error::{BiometricsError, ErrorKind};
pub use fake::FakeBackend;
pub use native::{NativeAuthOptions, NativeLocalAuth};
pub use options::{AuthOptions, BiometricStrength, BiometricType};

#[native_module("nsh-biometrics/native")]
fn native(registry: &mut Registry) {
    registry.class::<NativeLocalAuth>();
}
