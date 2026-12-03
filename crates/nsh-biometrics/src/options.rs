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
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct AuthOptions {
    pub biometric_only: bool,
    pub sensitive_transaction: bool,
    pub sticky_auth: bool,
    pub title: Option<String>,
    pub subtitle: Option<String>,
    pub biometric_strength: Option<BiometricStrength>,
    pub negative_button: Option<String>,
    pub fallback_title: Option<String>,
    pub cancel_title: Option<String>,
    pub polkit_action_id: Option<String>,
    pub timeout: Option<Duration>,
}
