use std::time::Duration;

use nsh_core::prelude::*;

use crate::{AuthOptions, BiometricStrength, BiometricType, BiometricsError, ErrorKind, LocalAuth};

/// Options passed to [`NativeLocalAuth::authenticate`].
#[derive(JsObject, Clone, Debug, Default)]
pub struct NativeAuthOptions {
    /// Require biometrics only; disallow device PIN/passcode fallback.
    pub biometric_only: Option<bool>,
    /// Android: ask for a confirming tap after a face or iris match. Defaults to `true`.
    pub sensitive_transaction: Option<bool>,
    /// Start the prompt again when the system takes it away, as when the app goes to the background.
    pub sticky_auth: Option<bool>,
    /// Open the system's enrollment settings when nothing is enrolled.
    pub use_error_dialogs: Option<bool>,
    /// Prompt dialog title.
    pub title: Option<String>,
    /// Prompt dialog subtitle.
    pub subtitle: Option<String>,
    /// Label for the Android negative button.
    pub negative_button: Option<String>,
    /// Label for the Apple fallback button.
    pub fallback_title: Option<String>,
    /// Label for the Apple cancel button.
    pub cancel_title: Option<String>,
    /// Minimum biometric class: `"strong"` or `"weak"`.
    pub biometric_strength: Option<String>,
    /// Polkit action ID on Linux.
    pub polkit_action_id: Option<String>,
    /// Maximum duration in milliseconds before rejecting with `ERR_BIOMETRICS_TIMEOUT`.
    pub timeout_ms: Option<u64>,
}

/// Native biometric and device-credential authentication handle exposed to TSX.
#[class]
pub struct NativeLocalAuth {
    auth: LocalAuth,
}

#[class]
impl NativeLocalAuth {
    /// Creates a new native authentication handle.
    pub fn new() -> NativeLocalAuth {
        NativeLocalAuth {
            auth: LocalAuth::new(),
        }
    }

    /// Returns whether the device supports biometrics or device credentials.
    pub async fn is_device_supported(this: Instance<Self>) -> Result<bool, JsError> {
        let auth = this.with(|native| native.auth.clone());
        auth.is_device_supported().await.map_err(into_js)
    }

    /// Returns whether biometric hardware is available and enrolled.
    pub async fn can_check_biometrics(this: Instance<Self>) -> Result<bool, JsError> {
        let auth = this.with(|native| native.auth.clone());
        auth.can_check_biometrics().await.map_err(into_js)
    }

    /// Returns what is usable (`"face"`, `"fingerprint"`, `"iris"`, `"strong"`, `"weak"`), empty when nothing is
    /// enrolled. On Android the sensor names are what the device has, not what the user enrolled.
    pub async fn available_biometrics(this: Instance<Self>) -> Result<Vec<String>, JsError> {
        let auth = this.with(|native| native.auth.clone());
        let kinds = auth.available_biometrics().await.map_err(into_js)?;
        Ok(kinds.into_iter().map(biometric_name).collect())
    }

    /// Prompts the user to authenticate and resolves `true` on success.
    pub async fn authenticate(
        this: Instance<Self>,
        reason: String,
        options: Option<NativeAuthOptions>,
    ) -> Result<bool, JsError> {
        let auth = this.with(|native| native.auth.clone());
        let options = to_auth_options(options.unwrap_or_default())?;
        auth.authenticate(&reason, &options).await.map_err(into_js)
    }

    /// Cancels an in-flight authentication prompt, returning `true` if one was active.
    pub async fn stop_authentication(this: Instance<Self>) -> Result<bool, JsError> {
        let auth = this.with(|native| native.auth.clone());
        auth.stop_authentication().await.map_err(into_js)
    }
}

impl Default for NativeLocalAuth {
    fn default() -> Self {
        Self::new()
    }
}

fn into_js(error: BiometricsError) -> JsError {
    let thrown = JsError::Error(error.kind().message().to_owned()).with_code(error.code());
    match error.status() {
        Some(status) => thrown.with("status", status),
        None => thrown,
    }
}

fn invalid(message: &str) -> JsError {
    JsError::Error(message.to_owned()).with_code(ErrorKind::InvalidArgument.code())
}

fn biometric_name(kind: BiometricType) -> String {
    match kind {
        BiometricType::Face => "face",
        BiometricType::Fingerprint => "fingerprint",
        BiometricType::Iris => "iris",
        BiometricType::Strong => "strong",
        BiometricType::Weak => "weak",
    }
    .to_owned()
}

fn to_auth_options(options: NativeAuthOptions) -> Result<AuthOptions, JsError> {
    let biometric_strength = match options.biometric_strength.as_deref() {
        None => None,
        Some("strong") => Some(BiometricStrength::Strong),
        Some("weak") => Some(BiometricStrength::Weak),
        Some(_) => return Err(invalid("biometricStrength must be \"strong\" or \"weak\"")),
    };
    Ok(AuthOptions {
        biometric_only: options.biometric_only.unwrap_or(false),
        sensitive_transaction: options.sensitive_transaction.unwrap_or(true),
        sticky_auth: options.sticky_auth.unwrap_or(false),
        use_error_dialogs: options.use_error_dialogs.unwrap_or(false),
        title: options.title,
        subtitle: options.subtitle,
        negative_button: options.negative_button,
        fallback_title: options.fallback_title,
        cancel_title: options.cancel_title,
        biometric_strength,
        polkit_action_id: options.polkit_action_id,
        timeout: options.timeout_ms.map(Duration::from_millis),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_kind_has_the_name_tsx_uses() {
        assert_eq!(biometric_name(BiometricType::Face), "face");
        assert_eq!(biometric_name(BiometricType::Fingerprint), "fingerprint");
        assert_eq!(biometric_name(BiometricType::Iris), "iris");
        assert_eq!(biometric_name(BiometricType::Strong), "strong");
        assert_eq!(biometric_name(BiometricType::Weak), "weak");
    }

    #[test]
    fn an_unknown_strength_is_refused_and_a_known_one_is_kept() {
        let refused = NativeAuthOptions {
            biometric_strength: Some("medium".to_owned()),
            ..NativeAuthOptions::default()
        };
        assert!(to_auth_options(refused).is_err());

        let weak = NativeAuthOptions {
            biometric_strength: Some("weak".to_owned()),
            ..NativeAuthOptions::default()
        };
        let options = to_auth_options(weak).ok();
        assert_eq!(
            options.and_then(|o| o.biometric_strength),
            Some(BiometricStrength::Weak)
        );
    }

    #[test]
    fn the_platform_status_reaches_javascript() {
        let JsError::Fields(fields) =
            into_js(BiometricsError::new(ErrorKind::Backend).with_status(-5))
        else {
            panic!("the error has no properties");
        };
        assert_eq!(fields.field("status"), Some(&(-5_i64).into()));
    }

    #[test]
    fn unset_options_keep_the_defaults() {
        let options = to_auth_options(NativeAuthOptions::default()).ok();
        assert_eq!(options, Some(AuthOptions::default()));
    }
}
