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

#[cfg(test)]
mod tests {
    use super::*;

    fn kind(answer: Answer) -> Result<bool, ErrorKind> {
        answer.map_err(|error| error.kind())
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
