# Changelog

## [0.6.1] - 2026-12-30

- Require NSH 0.12.0.

## [0.6.0] - 2026-12-28

### Fixed

- Android 8 to 11: the availability check no longer fails with `ERR_BIOMETRICS_BACKEND`, and Android 8 and 9 can authenticate.
- Android reports `NOT_ENROLLED`, `PERMANENTLY_LOCKED_OUT` and `PASSCODE_NOT_SET`.
- Errors in TSX keep the `status` of the platform.
- Windows: the Windows Hello availability check gives up after 10 seconds with `TIMEOUT`. Linux: so does cancelling a polkit check.

### Changed

- Breaking: on Windows, `biometricOnly` never opens a password or PIN prompt. It reads the fingerprint sensor without a dialog, and fails with `NOT_AVAILABLE` where only a face or an iris is enrolled.
- Breaking: on Windows, without `biometricOnly` only Windows Hello is used. The account password prompt is gone.
- Breaking: on Linux, `biometricOnly` checks a fingerprint through fprintd and needs no `polkitActionId`. It used polkit before, which accepts the password.
- Windows: availability lists the kinds that are enrolled. A device with only a PIN reports none.
- `stopAuthentication`, a dropped call and a timeout close the prompt. Android 8 and 9 cannot close their screen-lock screen.
- `sensitiveTransaction` is applied on Android 10 and later, and is on by default in Rust as in TSX.
- `negativeButton`, `fallbackTitle`, `cancelTitle` and `stickyAuth` are applied.
- `useErrorDialogs` (`use_error_dialogs` in Rust) opens the system settings on Android, Windows and macOS when nothing is enrolled.
- iOS and macOS: `biometricOnly` hides the "Enter Password" button.
- Android: the crate also declares `USE_FINGERPRINT`.

### Limits

- `biometricStrength` is enforced from Android 11. The web still has no prompt.
- The Windows fingerprint sensor path has not been tried with a real reader.

## [0.5.0] - 2026-12-27

- Require NSH 0.11.1.

## [0.4.0] - 2026-12-24

- Require NSH 0.11.0.

## [0.3.0] - 2026-12-18

- Require NSH 0.10.0.

## [0.2.0] - 2026-12-09

- Require NSH 0.9.
- CI run [48341510552](https://github.com/SuperNSH/biometrics/actions/runs/48341510552) was green on every job on 2026-12-09.

## [0.1.0] - 2026-11-24

- First release on crates.io.
