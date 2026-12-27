#![allow(dead_code)]

use crate::error::{BiometricsError, ErrorKind};

type Answer = Result<bool, BiometricsError>;

fn fail(kind: ErrorKind, status: i64) -> Answer {
    Err(BiometricsError::new(kind).with_status(status))
}

pub(crate) fn windows_verification(result: i32) -> Answer {
    let kind = match result {
        0 => return Ok(true),
        1 | 3 => ErrorKind::NotAvailable,
        2 => ErrorKind::NotEnrolled,
        5 => ErrorKind::LockedOut,
        6 => ErrorKind::Cancelled,
        _ => ErrorKind::Backend,
    };
    fail(kind, i64::from(result))
}

pub(crate) fn windows_biometric(status: i32) -> Answer {
    let kind = match status as u32 {
        0x8009_8005 => return Ok(false),
        0x8009_8004 => ErrorKind::Cancelled,
        0x8009_8003 | 0x8009_801B => ErrorKind::NotEnrolled,
        0x8009_8001 | 0x8007_0005 => ErrorKind::NotAvailable,
        _ => ErrorKind::Backend,
    };
    fail(kind, i64::from(status))
}

pub(crate) fn apple(code: isize) -> Answer {
    let kind = match code {
        -1 => return Ok(false),
        -2 | -3 | -4 | -9 => ErrorKind::Cancelled,
        -5 => ErrorKind::PasscodeNotSet,
        -7 => ErrorKind::NotEnrolled,
        -8 => ErrorKind::LockedOut,
        -6 | -11 | -12 | -13 => ErrorKind::NotAvailable,
        -1004 => ErrorKind::NoActivity,
        _ => ErrorKind::Backend,
    };
    fail(kind, code as i64)
}

pub(crate) fn apple_interrupted(code: isize) -> bool {
    matches!(code, -4 | -1004)
}

pub(crate) fn polkit_result(authorized: bool, challenge: bool, dismissed: bool) -> Answer {
    if authorized {
        Ok(true)
    } else if dismissed {
        Err(BiometricsError::new(ErrorKind::Cancelled))
    } else if challenge {
        Err(BiometricsError::new(ErrorKind::NotAvailable))
    } else {
        Ok(false)
    }
}

pub(crate) fn polkit_error(name: &str) -> Answer {
    let kind = match name.rsplit('.').next().unwrap_or_default() {
        "NotAuthorized" => return Ok(false),
        "Cancelled" => ErrorKind::Cancelled,
        // why: polkit answers Failed for an action that no policy file registers.
        "Failed" | "NotSupported" | "NoAgent" | "NoReply" | "Timeout" | "TimedOut"
        | "ServiceUnknown" | "NameHasNoOwner" | "AccessDenied" => ErrorKind::NotAvailable,
        _ => ErrorKind::Backend,
    };
    Err(BiometricsError::new(kind))
}

pub(crate) fn fprintd_status(result: &str, done: bool) -> Option<Answer> {
    Some(match result {
        "verify-match" => Ok(true),
        "verify-no-match" => Ok(false),
        "verify-retry-scan"
        | "verify-swipe-too-short"
        | "verify-finger-not-centered"
        | "verify-remove-and-retry"
            if !done =>
        {
            return None;
        }
        "verify-disconnected" => Err(BiometricsError::new(ErrorKind::NotAvailable)),
        _ => Err(BiometricsError::new(ErrorKind::Backend)),
    })
}

pub(crate) fn fprintd_error(name: &str) -> BiometricsError {
    let kind = match name.rsplit('.').next().unwrap_or_default() {
        "AlreadyInUse" => ErrorKind::InProgress,
        "NoEnrolledPrints" => ErrorKind::NotEnrolled,
        "NoSuchDevice" | "PermissionDenied" | "ServiceUnknown" | "NameHasNoOwner"
        | "AccessDenied" => ErrorKind::NotAvailable,
        _ => ErrorKind::Backend,
    };
    BiometricsError::new(kind)
}

pub(crate) fn android(code: i32) -> Answer {
    let kind = match code {
        0 => return Ok(true),
        1 | 12 => ErrorKind::NotAvailable,
        3 => ErrorKind::Timeout,
        5 | 10 | 13 => ErrorKind::Cancelled,
        7 => ErrorKind::LockedOut,
        9 => ErrorKind::PermanentlyLockedOut,
        11 => ErrorKind::NotEnrolled,
        14 => ErrorKind::PasscodeNotSet,
        _ => ErrorKind::Backend,
    };
    fail(kind, i64::from(code))
}

pub(crate) fn android_interrupted(code: i32) -> bool {
    code == 5
}

pub(crate) fn android_can_authenticate(code: i32) -> Result<(), BiometricsError> {
    let kind = match code {
        0 => return Ok(()),
        11 => ErrorKind::NotEnrolled,
        -2 | 1 | 12 | 15 => ErrorKind::NotAvailable,
        _ => ErrorKind::Backend,
    };
    Err(BiometricsError::new(kind).with_status(i64::from(code)))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn kind(answer: Answer) -> Result<bool, ErrorKind> {
        answer.map_err(|error| error.kind())
    }

    #[test]
    fn each_apple_error_maps_to_one_code() {
        let cases = [
            (-1, Ok(false)),
            (-2, Err(ErrorKind::Cancelled)),
            (-3, Err(ErrorKind::Cancelled)),
            (-4, Err(ErrorKind::Cancelled)),
            (-5, Err(ErrorKind::PasscodeNotSet)),
            (-6, Err(ErrorKind::NotAvailable)),
            (-7, Err(ErrorKind::NotEnrolled)),
            (-8, Err(ErrorKind::LockedOut)),
            (-9, Err(ErrorKind::Cancelled)),
            (-10, Err(ErrorKind::Backend)),
            (-1004, Err(ErrorKind::NoActivity)),
        ];
        for (code, expected) in cases {
            assert_eq!(kind(apple(code)), expected, "code {code}");
        }
        assert!(apple_interrupted(-4) && !apple_interrupted(-2));
    }

    #[test]
    fn polkit_passes_only_an_authorized_subject() {
        assert_eq!(kind(polkit_result(true, false, false)), Ok(true));
        assert_eq!(kind(polkit_result(false, false, false)), Ok(false));
        assert_eq!(
            kind(polkit_result(false, true, true)),
            Err(ErrorKind::Cancelled)
        );
        assert_eq!(
            kind(polkit_result(false, true, false)),
            Err(ErrorKind::NotAvailable)
        );
        let errors = [
            ("NotAuthorized", Ok(false)),
            ("Cancelled", Err(ErrorKind::Cancelled)),
            ("Failed", Err(ErrorKind::NotAvailable)),
            ("CancellationIdNotUnique", Err(ErrorKind::Backend)),
        ];
        for (name, expected) in errors {
            let name = format!("org.freedesktop.PolicyKit1.Error.{name}");
            assert_eq!(kind(polkit_error(&name)), expected, "{name}");
        }
    }

    #[test]
    fn only_a_matched_finger_passes_fprintd() {
        let status = |result, done| fprintd_status(result, done).map(kind);
        assert_eq!(status("verify-match", true), Some(Ok(true)));
        assert_eq!(status("verify-no-match", true), Some(Ok(false)));
        assert_eq!(status("verify-retry-scan", false), None);
        assert_eq!(status("verify-remove-and-retry", false), None);
        assert_eq!(
            status("verify-disconnected", true),
            Some(Err(ErrorKind::NotAvailable))
        );
        assert_eq!(
            status("verify-unknown-error", true),
            Some(Err(ErrorKind::Backend))
        );
        assert_eq!(
            fprintd_error("net.reactivated.Fprint.Error.AlreadyInUse").kind(),
            ErrorKind::InProgress
        );
    }

    #[test]
    fn each_android_error_maps_to_one_code() {
        let cases = [
            (0, Ok(true)),
            (1, Err(ErrorKind::NotAvailable)),
            (2, Err(ErrorKind::Backend)),
            (3, Err(ErrorKind::Timeout)),
            (5, Err(ErrorKind::Cancelled)),
            (7, Err(ErrorKind::LockedOut)),
            (9, Err(ErrorKind::PermanentlyLockedOut)),
            (10, Err(ErrorKind::Cancelled)),
            (11, Err(ErrorKind::NotEnrolled)),
            (12, Err(ErrorKind::NotAvailable)),
            (13, Err(ErrorKind::Cancelled)),
            (14, Err(ErrorKind::PasscodeNotSet)),
        ];
        for (code, expected) in cases {
            assert_eq!(kind(android(code)), expected, "code {code}");
        }
        assert!(android_interrupted(5) && !android_interrupted(10));
        let check = |code| android_can_authenticate(code).map_err(|error| error.kind());
        assert_eq!(check(0), Ok(()));
        assert_eq!(check(11), Err(ErrorKind::NotEnrolled));
        assert_eq!(check(12), Err(ErrorKind::NotAvailable));
    }

    #[test]
    fn only_a_verified_result_passes_windows_hello() {
        let expected = [
            Ok(true),
            Err(ErrorKind::NotAvailable),
            Err(ErrorKind::NotEnrolled),
            Err(ErrorKind::NotAvailable),
            Err(ErrorKind::Backend),
            Err(ErrorKind::LockedOut),
            Err(ErrorKind::Cancelled),
            Err(ErrorKind::Backend),
        ];
        for (result, expected) in expected.into_iter().enumerate() {
            assert_eq!(kind(windows_verification(result as i32)), expected);
        }
    }

    #[test]
    fn a_windows_biometric_failure_never_passes() {
        let cases = [
            (0x8009_8005_u32, Ok(false)),
            (0x8009_8004, Err(ErrorKind::Cancelled)),
            (0x8009_8003, Err(ErrorKind::NotEnrolled)),
            (0x8009_801B, Err(ErrorKind::NotEnrolled)),
            (0x8009_8001, Err(ErrorKind::NotAvailable)),
            (0x8007_0005, Err(ErrorKind::NotAvailable)),
            (0x8000_4005, Err(ErrorKind::Backend)),
        ];
        for (status, expected) in cases {
            assert_eq!(kind(windows_biometric(status as i32)), expected);
        }
    }
}
