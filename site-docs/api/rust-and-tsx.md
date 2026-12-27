---
title: Rust & TSX API
summary: Public exports of nsh-biometrics in both languages.
---

## Rust exports (`nsh_biometrics`)

- **Authentication:** `LocalAuth` with `new`, `with_backend`, `is_device_supported`, `can_check_biometrics`, `available_biometrics`, `authenticate(reason, &options)` and `stop_authentication`.
- **Options:** `AuthOptions`, `BiometricStrength`, `BiometricType`. `AuthOptions` is built from `default()` and then assigned field by field.
- **Reactive availability:** `use_biometric_availability`, `use_biometric_availability_for`, `BiometricAvailability` (`state`, `refresh`), `AvailabilityState`, `Availability`.
- **Errors:** `BiometricsError` (`kind`, `code`, `status`), `ErrorKind`.
- **Backends and tests:** `Backend`, `BackendFuture`, `PromptDone`, `FakeBackend`.
- **TSX bridge:** `NativeLocalAuth`, `NativeAuthOptions`.

## TSX exports (`"nsh-biometrics"`)

- **Authentication:** `LocalAuth` with `isDeviceSupported`, `canCheckBiometrics`, `getAvailableBiometrics`, `authenticate({ localizedReason, options })` and `stopAuthentication`. Types: `AuthenticateArgs`, `AuthOptions`, `BiometricStrength`, `BiometricType`.
- **Reactive availability:** `useBiometricAvailability`, with types `UseBiometricAvailabilityOptions`, `BiometricAvailability`, `Availability`, `AvailabilityState`.
- **Errors:** `BiometricsError` (`code`, `message`, `status`), `BiometricsErrorCode`, `biometricsError`, `asBiometricsError`.
- **Backends:** `AuthBackend`, `rustBackend` (the default), `memoryBackend` with `MemoryAuth` and `MemoryAuthConfig`.

## Subpaths

- `nsh-biometrics/rust`: `rustBackend`.
- `nsh-biometrics/memory`: `memoryBackend`.

Sources: [tsx/index.ts](https://github.com/SuperNSH/biometrics/blob/master/tsx/index.ts) and [src/lib.rs](https://github.com/SuperNSH/biometrics/blob/master/src/lib.rs).
