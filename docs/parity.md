# Parity with `local_auth`

Each row names one API of Flutter's `local_auth` (the names come from `packages/local_auth` in `flutter/packages`, read on 2026-11-07), the status here, and the test that covers it.

Status words:

- **Done**: works on every platform the row names, as Flutter does.
- **Partial**: works, with a limit named in the row.
- **Accepted**: the name is accepted and passed on, but the platform does nothing with it.
- **Platform only**: the effect exists on a device and no CI runner can show it; the test checks what the library passes on.

Rust test names are in `tests/`. TypeScript tests are in `examples/tsx-app/tests/`.

## Methods of `LocalAuthentication`

| `local_auth` | Rust | TypeScript | Status | Covered by |
|---|---|---|---|---|
| `authenticate({ localizedReason })` | `LocalAuth::authenticate(reason, &options)` | `LocalAuth.authenticate({ localizedReason })` | Done. `Ok(true)` passed, `Ok(false)` failed or declined, an error with a code otherwise | `a_call_resolves_once_with_the_system_answer`; "a decline resolves false" in `auth.test.tsx` |
| `authenticate(authMessages: …)` | `AuthOptions` | `AuthOptions` | Partial. Android: `title`, `subtitle`, `negativeButton`. Apple: `fallbackTitle`, `cancelTitle`. Other texts are the platform's own | `the_reason_and_the_polkit_action_reach_the_backend` |
| `authenticate(biometricOnly:)` | `AuthOptions::biometric_only` | `biometricOnly` | Done. No passcode, PIN or password passes it. Windows and Linux verify the fingerprint only | `a_runner_without_windows_hello_is_never_asked_for_a_password`, `the_linux_backend_against_a_mock_system_bus` |
| `authenticate(sensitiveTransaction:)` | `AuthOptions::sensitive_transaction` | `sensitiveTransaction` | Done on Android 10 and later | `unset_options_keep_the_defaults` |
| `authenticate(persistAcrossBackgrounding:)` | `AuthOptions::sticky_auth` | `stickyAuth` | Done on Apple and Android. Flutter's `stickyAuth` maps here | `a_sticky_prompt_starts_again_after_an_interruption` |
| `authenticate(options.useErrorDialogs:)` | `AuthOptions::use_error_dialogs` | `useErrorDialogs` | Partial. Opens the system settings on Android, Windows and macOS. iOS and Linux cannot | Platform only |
| not in `local_auth` | `AuthOptions::timeout` | `timeoutMs` | Done. Opt-in. Closes the prompt and resolves `ERR_BIOMETRICS_TIMEOUT` | `a_timeout_closes_the_platform_prompt`; "a timeout closes the platform prompt" in `auth.test.tsx` |
| `stopAuthentication()` | `LocalAuth::stop_authentication()` | `LocalAuth.stopAuthentication()` | Done, except the screen-lock screen of Android 8 and 9, which no call closes | `dropping_the_call_cancels_the_prompt`; `tests/device/tests/stop.test.tsx` |
| `canCheckBiometrics` (getter) | `LocalAuth::can_check_biometrics()` | `LocalAuth.canCheckBiometrics()` | Done. Apple `canEvaluatePolicy`; Android `BiometricManager`, `FingerprintManager` before Android 10; Windows Hello with an enrolled biometric; Linux an fprintd finger; web `false` | `the_device_queries_pass_through_the_backend`; `tests/device` |
| `isDeviceSupported()` | `LocalAuth::is_device_supported()` | `LocalAuth.isDeviceSupported()` | Done. Apple `DeviceOwnerAuthentication`; Android `KeyguardManager.isDeviceSecure`; Windows Hello available; Linux polkit or an fprintd finger; web `false` | `the_device_queries_pass_through_the_backend`; `tests/device` |
| `getAvailableBiometrics()` | `LocalAuth::available_biometrics()` | `LocalAuth.getAvailableBiometrics()` | Partial. Empty when nothing is enrolled. Android reports the sensors the device has, not which is enrolled; Linux `fingerprint` only | `each_kind_has_the_name_tsx_uses`; `tests/device` |

## `BiometricType`

| `local_auth` | Rust | TypeScript | Status | Covered by |
|---|---|---|---|---|
| `face` | `BiometricType::Face` | `"face"` | Done | `each_kind_has_the_name_tsx_uses` |
| `fingerprint` | `BiometricType::Fingerprint` | `"fingerprint"` | Done | `each_kind_has_the_name_tsx_uses` |
| `iris` | `BiometricType::Iris` | `"iris"` | Done (Apple Optic ID; Android iris feature) | `each_kind_has_the_name_tsx_uses` |
| `strong` | `BiometricType::Strong` | `"strong"` | Done (Android class 3, from Android 11; Windows) | `each_kind_has_the_name_tsx_uses` |
| `weak` | `BiometricType::Weak` | `"weak"` | Done (Android class 2) | `each_kind_has_the_name_tsx_uses` |

## `LocalAuthExceptionCode`

Flutter reports these as `LocalAuthException` codes. This library reports the codes in the right column. The mapping is in `src/platform/codes.rs` and `src/error.rs`.

| `local_auth` code | Code here | Status | Covered by |
|---|---|---|---|
| `authInProgress` | `ERR_BIOMETRICS_IN_PROGRESS` | Done | `a_second_prompt_is_refused_while_one_runs` |
| `uiUnavailable` | `ERR_BIOMETRICS_NO_ACTIVITY` | Done on Apple and Android | `each_apple_error_maps_to_one_code` |
| `userCanceled` | `ERR_BIOMETRICS_CANCELLED` | Done | `every_kind_reaches_the_caller_with_its_code` |
| `timeout` | `ERR_BIOMETRICS_TIMEOUT` | Done | `each_android_error_maps_to_one_code` |
| `systemCanceled` | `ERR_BIOMETRICS_CANCELLED` | Done | `each_apple_error_maps_to_one_code`, `each_android_error_maps_to_one_code` |
| `noCredentialsSet` | `ERR_BIOMETRICS_PASSCODE_NOT_SET` | Done on Apple and Android | `each_apple_error_maps_to_one_code`, `each_android_error_maps_to_one_code` |
| `noBiometricsEnrolled` | `ERR_BIOMETRICS_NOT_ENROLLED` | Done | `each_apple_error_maps_to_one_code`, `each_android_error_maps_to_one_code`; `tests/device` |
| `noBiometricHardware` | `ERR_BIOMETRICS_NOT_AVAILABLE` | Done | `each_apple_error_maps_to_one_code`, `each_android_error_maps_to_one_code` |
| `biometricHardwareTemporarilyUnavailable` | `ERR_BIOMETRICS_NOT_AVAILABLE` | Done | `each_android_error_maps_to_one_code` |
| `temporaryLockout` | `ERR_BIOMETRICS_LOCKED_OUT` | Done | `each_apple_error_maps_to_one_code`, `each_android_error_maps_to_one_code` |
| `biometricLockout` | `ERR_BIOMETRICS_PERMANENTLY_LOCKED_OUT` | Done on Android. The other platforms report a lockout | `each_android_error_maps_to_one_code` |
| `userRequestedFallback` | `ERR_BIOMETRICS_CANCELLED` | Done. Apple's fallback button on a biometrics-only prompt | `each_apple_error_maps_to_one_code` |
| `deviceError` | `ERR_BIOMETRICS_BACKEND` | Done, with the platform's number in `status` | `a_platform_status_is_kept_with_its_error`; `the_platform_status_reaches_javascript` |
| `unknownError` | `ERR_BIOMETRICS_BACKEND` | Done | `each_apple_error_maps_to_one_code`, `each_android_error_maps_to_one_code` |

The library adds three codes Flutter does not have: `ERR_BIOMETRICS_INVALID_ARGUMENT` (an empty reason, or a Linux call without a polkit action), `ERR_BIOMETRICS_NOT_AVAILABLE` on the web, which `authenticate` returns, as `docs/brief.md` asks, and `ERR_BIOMETRICS_TIMEOUT`, which the opt-in `timeout` option resolves with.

## Verification

The rows marked "Platform only" are not exercised: CI cannot show them. `tests/device` runs on Android emulators and the iOS simulator. Nothing has been tried on a real device.
