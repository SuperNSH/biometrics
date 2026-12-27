---
title: Overview & Installation
summary: Face ID, Touch ID, Android biometrics, Windows Hello and polkit prompts for Native Shell apps in Rust and TSX.
---

## What it is

`nsh-biometrics` asks the operating system to verify the person using the device. It reports what the device can do, shows the system prompt, and returns `true` (passed), `false` (failed or declined), or an error with a stable code. The names follow Flutter's `local_auth`.

- One prompt runs at a time. A second call fails with `ERR_BIOMETRICS_IN_PROGRESS`.
- A reactive availability read checks again when the app returns to the foreground.
- The TSX class and the Rust struct are both called `LocalAuth`.

## Installation

```bash
# TSX
nsh add nsh-biometrics

# Rust
cargo add nsh-biometrics
```

TSX imports come from `nsh-biometrics`, `nsh-biometrics/rust` and `nsh-biometrics/memory`.

## Quick start

Ask for authentication with a reason the user can read. Linux also needs a polkit action id.

```tsx
import { signal, Text, View } from "nsh";
import { BiometricsError, LocalAuth } from "nsh-biometrics";

const auth = new LocalAuth();
const result = signal("locked");

export function UnlockScreen() {
  const unlock = () => {
    auth
      .authenticate({
        localizedReason: "Unlock your notes",
        options: { polkitActionId: "com.example.notes.unlock" },
      })
      .then(
        (passed) => result.set(passed ? "unlocked" : "locked"),
        (error: unknown) => result.set(error instanceof BiometricsError ? error.code : "unknown error"),
      );
  };

  return (
    <View class="flex-1 gap-3 p-4">
      <Text>{result()}</Text>
      <Text role="button" onPress={unlock}>Unlock</Text>
    </View>
  );
}
```

```rust
use nsh_biometrics::{AuthOptions, BiometricsError, LocalAuth};

pub async fn unlock() -> Result<bool, BiometricsError> {
    let mut options = AuthOptions::default();
    options.polkit_action_id = Some("com.example.notes.unlock".to_owned());
    LocalAuth::new()
        .authenticate("Unlock your notes", &options)
        .await
}
```

## Platform setup

- **iOS:** the crate declares a default `NSFaceIDUsageDescription`. Set your own wording under `ios.infoPlist` in the app's `nsh.json`.
- **Android:** the crate declares the `USE_BIOMETRIC` and `USE_FINGERPRINT` permissions.
- **Linux:** pass a polkit action id, and install a policy file that defines that action.

```json
{
  "ios": {
    "infoPlist": { "NSFaceIDUsageDescription": "Unlock your notes with Face ID." }
  }
}
```

## Platform support

| Platform | Prompt | Biometric kinds reported |
| --- | --- | --- |
| iOS, macOS | LocalAuthentication | `face`, `fingerprint` or `iris`, only when one is enrolled |
| Android | BiometricPrompt | `strong` or `weak`, plus the sensor features the device has |
| Windows | Windows Hello | `fingerprint`, `face` or `iris` as enrolled, plus `strong` |
| Linux | polkit | `fingerprint` when fprintd has an enrolled finger |
| Web | None | Nothing. `authenticate` fails with `ERR_BIOMETRICS_NOT_AVAILABLE` |

## Limits

- Builds and passes tests in CI. Not yet tried on a real device.
- `useErrorDialogs` does nothing on iOS and Linux.
- Linux cannot show the reason: polkit shows the message in the action's policy file.

See the [parity notes](https://github.com/SuperNSH/biometrics/blob/master/docs/parity.md) for the full mapping to `local_auth`.
