---
title: Prompts, timeouts and errors
summary: Check availability, run one prompt, and handle every answer.
---

## Check before you ask

`isDeviceSupported` says whether the device can authenticate at all, including by passcode or PIN. `canCheckBiometrics` is about biometrics. `useBiometricAvailability` reads both, plus the list of kinds, and returns a state that is `checking`, `ready` or `failed`.

```tsx
import { Text } from "nsh";
import { useBiometricAvailability } from "nsh-biometrics";

export function Availability() {
  const availability = useBiometricAvailability();
  const label = () => {
    const state = availability.state();
    if (state.status === "checking") return "Checking";
    if (state.status === "failed") return state.error.code;
    return state.availability.deviceSupported ? "Ready" : "Not available";
  };
  return <Text>{label()}</Text>;
}
```

```rust
use nsh_biometrics::{AvailabilityState, use_biometric_availability};
use nsh_core::prelude::*;

#[component]
pub fn Availability() -> impl IntoElement {
    let availability = use_biometric_availability();
    text(move || match availability.state() {
        AvailabilityState::Checking => "Checking".to_owned(),
        AvailabilityState::Failed(error) => error.code().to_owned(),
        AvailabilityState::Ready(report) if report.device_supported => "Ready".to_owned(),
        AvailabilityState::Ready(_) => "Not available".to_owned(),
    })
}
```

Call `refresh()` to read again. The read also runs when the app becomes active, because the user may have enrolled a finger or face in the system settings.

## Choose the options

- `biometricOnly` (`biometric_only`) removes the passcode fallback on Apple and Android. Linux and Windows ignore it.
- `biometricStrength` (`biometric_strength`) picks the Android class, `strong` by default.
- `title` and `subtitle` set the Android prompt text. Windows uses `title` too. Without a title, both use the reason.
- `polkitActionId` (`polkit_action_id`) is required on Linux. Without it the call fails with `ERR_BIOMETRICS_INVALID_ARGUMENT`.

An empty reason or a zero timeout also fails with `ERR_BIOMETRICS_INVALID_ARGUMENT`.

## Cancel and timeout

`stopAuthentication` resolves the pending call with `ERR_BIOMETRICS_CANCELLED` at once. The system prompt stays on screen until the user answers it, and a new call fails with `ERR_BIOMETRICS_IN_PROGRESS` until then.

A timeout (`timeoutMs` in TSX, `timeout` in Rust) resolves the call with `ERR_BIOMETRICS_TIMEOUT` and lets the next call start. The first prompt is still on screen, so a new one can stack over it. No timeout is set by default. The Rust timer does not run on the web.

```tsx
import { LocalAuth } from "nsh-biometrics";

const auth = new LocalAuth();

export function unlockWithin30Seconds() {
  return auth.authenticate({
    localizedReason: "Confirm the transfer",
    options: { biometricOnly: true, timeoutMs: 30_000 },
  });
}
```

```rust
use std::time::Duration;

use nsh_biometrics::{AuthOptions, BiometricsError, LocalAuth};

pub async fn unlock_within_30_seconds() -> Result<bool, BiometricsError> {
    let mut options = AuthOptions::default();
    options.biometric_only = true;
    options.timeout = Some(Duration::from_secs(30));
    LocalAuth::new()
        .authenticate("Confirm the transfer", &options)
        .await
}
```

## Error codes

| Code | Meaning |
| --- | --- |
| `ERR_BIOMETRICS_NOT_AVAILABLE` | No biometrics or device credentials can be used here |
| `ERR_BIOMETRICS_NOT_ENROLLED` | No biometric is enrolled |
| `ERR_BIOMETRICS_LOCKED_OUT` | Too many failed attempts |
| `ERR_BIOMETRICS_PERMANENTLY_LOCKED_OUT` | Defined, but the platforms report a lockout instead |
| `ERR_BIOMETRICS_PASSCODE_NOT_SET` | No device passcode. Android reports `NOT_AVAILABLE` for this |
| `ERR_BIOMETRICS_CANCELLED` | The user, the system or your code cancelled |
| `ERR_BIOMETRICS_TIMEOUT` | The timeout passed |
| `ERR_BIOMETRICS_IN_PROGRESS` | Another prompt is running |
| `ERR_BIOMETRICS_NO_ACTIVITY` | There is no screen to show the prompt on |
| `ERR_BIOMETRICS_BACKEND` | The platform service failed |
| `ERR_BIOMETRICS_INVALID_ARGUMENT` | An argument is empty or not allowed |

## Test without a sensor

In TSX, pass `memoryBackend` to `LocalAuth` and answer the prompt from the test. In Rust, use `LocalAuth::with_backend(FakeBackend::new())`.

```tsx
import { LocalAuth } from "nsh-biometrics";
import { memoryBackend } from "nsh-biometrics/memory";

export async function fakeUnlock() {
  const backend = memoryBackend({ biometrics: ["fingerprint"] });
  const auth = new LocalAuth({ backend });
  const passed = auth.authenticate({ localizedReason: "Test" });
  backend.finishPrompt(true);
  return passed;
}
```

```rust
use nsh_biometrics::{BiometricType, FakeBackend, LocalAuth};

pub fn fake_auth() -> LocalAuth {
    let backend = FakeBackend::new();
    backend.set_available_biometrics(Ok(vec![BiometricType::Fingerprint]));
    LocalAuth::with_backend(backend)
}
```
