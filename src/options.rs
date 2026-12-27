use std::time::Duration;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum BiometricType {
    Face,
    Fingerprint,
    Iris,
    Strong,
    Weak,
}

#[non_exhaustive]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum BiometricStrength {
    #[default]
    Strong,
    Weak,
}

#[non_exhaustive]
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AuthOptions {
    pub biometric_only: bool,
    pub sensitive_transaction: bool,
    pub sticky_auth: bool,
    pub use_error_dialogs: bool,
    pub title: Option<String>,
    pub subtitle: Option<String>,
    pub biometric_strength: Option<BiometricStrength>,
    pub negative_button: Option<String>,
    pub fallback_title: Option<String>,
    pub cancel_title: Option<String>,
    pub polkit_action_id: Option<String>,
    pub timeout: Option<Duration>,
}

impl Default for AuthOptions {
    fn default() -> Self {
        Self {
            biometric_only: false,
            sensitive_transaction: true,
            sticky_auth: false,
            use_error_dialogs: false,
            title: None,
            subtitle: None,
            biometric_strength: None,
            negative_button: None,
            fallback_title: None,
            cancel_title: None,
            polkit_action_id: None,
            timeout: None,
        }
    }
}
