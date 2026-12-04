use std::fmt;

#[non_exhaustive]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ErrorKind {
    NotAvailable,
    NotEnrolled,
    LockedOut,
    PermanentlyLockedOut,
    PasscodeNotSet,
    Cancelled,
    Timeout,
    InProgress,
    NoActivity,
    Backend,
    InvalidArgument,
}

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("{}", .kind.message())]
pub struct BiometricsError {
    kind: ErrorKind,
    status: Option<i64>,
}

impl BiometricsError {
    pub fn new(kind: ErrorKind) -> Self {
        Self { kind, status: None }
    }

    #[must_use]
    pub fn with_status(mut self, status: i64) -> Self {
        self.status = Some(status);
        self
    }

    pub fn kind(&self) -> ErrorKind {
        self.kind
    }

    pub fn status(&self) -> Option<i64> {
        self.status
    }

    pub fn code(&self) -> &'static str {
        self.kind.code()
    }
}

impl ErrorKind {
    pub fn code(self) -> &'static str {
        match self {
            ErrorKind::NotAvailable => "ERR_BIOMETRICS_NOT_AVAILABLE",
            ErrorKind::NotEnrolled => "ERR_BIOMETRICS_NOT_ENROLLED",
            ErrorKind::LockedOut => "ERR_BIOMETRICS_LOCKED_OUT",
            ErrorKind::PermanentlyLockedOut => "ERR_BIOMETRICS_PERMANENTLY_LOCKED_OUT",
            ErrorKind::PasscodeNotSet => "ERR_BIOMETRICS_PASSCODE_NOT_SET",
            ErrorKind::Cancelled => "ERR_BIOMETRICS_CANCELLED",
            ErrorKind::Timeout => "ERR_BIOMETRICS_TIMEOUT",
            ErrorKind::InProgress => "ERR_BIOMETRICS_IN_PROGRESS",
            ErrorKind::NoActivity => "ERR_BIOMETRICS_NO_ACTIVITY",
            ErrorKind::Backend => "ERR_BIOMETRICS_BACKEND",
            ErrorKind::InvalidArgument => "ERR_BIOMETRICS_INVALID_ARGUMENT",
        }
    }

    pub fn message(self) -> &'static str {
        match self {
            ErrorKind::NotAvailable => {
                "Biometrics and device credentials are not available on this device."
            }
            ErrorKind::NotEnrolled => "No biometric is enrolled. Add one in the system settings.",
            ErrorKind::LockedOut => {
                "Too many failed attempts. Try again later or use the device passcode."
            }
            ErrorKind::PermanentlyLockedOut => {
                "Biometrics are locked. Sign in with the device passcode to unlock them."
            }
            ErrorKind::PasscodeNotSet => "Set a device passcode in the system settings first.",
            ErrorKind::Cancelled => "The authentication was cancelled.",
            ErrorKind::Timeout => "The authentication timed out. Try again.",
            ErrorKind::InProgress => {
                "Another authentication is already running. Wait for it to finish."
            }
            ErrorKind::NoActivity => "There is no screen to show the prompt on right now.",
            ErrorKind::Backend => "The platform's authentication service failed.",
            ErrorKind::InvalidArgument => "An argument is empty or not allowed on this platform.",
        }
    }
}

impl fmt::Display for ErrorKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.code())
    }
}
