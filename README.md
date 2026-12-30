# nsh-biometrics

Biometric and device-credential authentication for [Native Shell](https://nsh.dev) apps, in Rust and in TSX: Face ID and Touch ID, Android biometrics, Windows Hello, and the Linux desktop's own prompt through polkit. The names follow Flutter's [`local_auth`](https://pub.dev/packages/local_auth), so an app that knows `local_auth` knows this one.

What it does:

- Asks whether the device can authenticate at all, whether a biometric is enrolled, and which kinds exist.
- Shows the system prompt and returns `true` (passed), `false` (failed or declined), or an error with a stable code such as `ERR_BIOMETRICS_LOCKED_OUT`.
- Lets one prompt run at a time, and answers each call exactly once.
- Re-checks availability when the app returns to the foreground, since enrollment can change in the system settings.

`docs/parity.md` lists every `local_auth` name and what it does here. `docs/decisions.md` says why each choice was made.

## Install

In the app's directory:

```sh
nsh add nsh-biometrics
```

Needs NSH 0.12.0 or later.

The TSX imports are `nsh-biometrics`, `nsh-biometrics/rust` and `nsh-biometrics/memory`.

## Try the demo

The demo in `examples/demo` shows what the device reports and a button that authenticates. Open it on the web at https://supernsh.github.io/biometrics/ (the web is an unsupported target, so it reports nothing available), or download a build of the latest `master`:

| Platform | Download |
|---|---|
| macOS (Apple silicon) | [biometrics-demo-macos-arm64.zip](https://github.com/SuperNSH/biometrics/releases/latest/download/biometrics-demo-macos-arm64.zip) |
| macOS (Intel) | [biometrics-demo-macos-x86_64.zip](https://github.com/SuperNSH/biometrics/releases/latest/download/biometrics-demo-macos-x86_64.zip) |
| Linux x86_64 | [biometrics-demo-linux-x86_64.tar.gz](https://github.com/SuperNSH/biometrics/releases/latest/download/biometrics-demo-linux-x86_64.tar.gz) |
| Linux arm64 | [biometrics-demo-linux-arm64.tar.gz](https://github.com/SuperNSH/biometrics/releases/latest/download/biometrics-demo-linux-arm64.tar.gz) |
| Windows x86_64 | [biometrics-demo-windows-x86_64.zip](https://github.com/SuperNSH/biometrics/releases/latest/download/biometrics-demo-windows-x86_64.zip) |
| Windows arm64 | [biometrics-demo-windows-arm64.zip](https://github.com/SuperNSH/biometrics/releases/latest/download/biometrics-demo-windows-arm64.zip) |
| iOS simulator | [biometrics-demo-ios-simulator.zip](https://github.com/SuperNSH/biometrics/releases/latest/download/biometrics-demo-ios-simulator.zip) |
| Android (arm64) | [biometrics-demo-android.apk](https://github.com/SuperNSH/biometrics/releases/latest/download/biometrics-demo-android.apk) |
| Web (static site) | [biometrics-demo-web.tar.gz](https://github.com/SuperNSH/biometrics/releases/latest/download/biometrics-demo-web.tar.gz) |

- **macOS:** the app is signed ad hoc, not notarized, and needs macOS 14 or later. macOS quarantines what a browser downloads, so clear that before opening it: `xattr -dr com.apple.quarantine <the unzipped .app>`.
- **iOS simulator:** an arm64 simulator build, so it needs Xcode with an iOS simulator runtime on an Apple silicon Mac. Unzip it and install it on a booted simulator with `xcrun simctl install booted <the unzipped .app>`, or drag the `.app` onto the simulator window.

## Install and use it in Rust

Add the crate to `Cargo.toml`:

```toml
[dependencies]
nsh-biometrics = "0.6"
```

```rust
use nsh_biometrics::{AuthOptions, BiometricsError, LocalAuth};

async fn unlock(auth: &LocalAuth) -> Result<bool, BiometricsError> {
    if !auth.is_device_supported().await? {
        return Ok(false);
    }
    auth.authenticate("Unlock your notes", &AuthOptions::default()).await
}
```

Match on `error.code()` for the cases an app handles, such as `ERR_BIOMETRICS_NOT_ENROLLED` or `ERR_BIOMETRICS_CANCELLED`. Where the platform gave its own error number, `status` has it.

For a reactive screen, read availability with `use_biometric_availability()` inside a component. A binding on its `state()` runs again only when the answer changes.

## Install and use it in TSX

After `nsh add nsh-biometrics`, import as below. From a local checkout instead, add a path dependency in the app's `nsh.json`:

```json
{
  "name": "My app",
  "id": "com.example.app",
  "version": "0.1.0",
  "build": 1,
  "entry": "App.tsx",
  "dependencies": {
    "nsh-biometrics": { "path": "path/to/biometrics" }
  }
}
```

```tsx
import { mount, Text, View } from "nsh";
import { BiometricsError, LocalAuth } from "nsh-biometrics";

const auth = new LocalAuth();

function App() {
  const unlock = () => {
    auth.authenticate({ localizedReason: "Unlock your notes" }).then(
      (passed) => console.log(passed ? "unlocked" : "not unlocked"),
      (error: unknown) => console.log(error instanceof BiometricsError ? error.code : "unknown error"),
    );
  };
  return (
    <View class="flex-1 p-4">
      <Text role="button" onPress={unlock} class="rounded-(--radius) bg-muted px-3 py-2">Unlock</Text>
    </View>
  );
}

mount(App);
```

**iOS needs `NSFaceIDUsageDescription` in `Info.plist` before an app uses Face ID.** Apple ends an iOS app that asks for Face ID without it; Touch ID and the passcode do not need it. NSH writes the app's own `Info.plist` keys from `ios.infoPlist` in `nsh.json`, as `examples/demo/nsh.json` does:

```json
{
  "ios": {
    "infoPlist": { "NSFaceIDUsageDescription": "Unlock your notes with Face ID." }
  }
}
```

`examples/demo` is a complete app: a button that authenticates and shows the result. [Try the demo](#try-the-demo) links its builds. `examples/tsx-app` holds the TSX example and tests, and `examples/rust-app` holds the Rust example and headless test.

## Platforms

| Platform | `authenticate` | With `biometricOnly` |
|---|---|---|
| iOS, macOS | `LAContext`, with the passcode as fallback | `LAContext`, biometrics only |
| Android 9 and later | `BiometricPrompt`, with the screen lock as fallback | `BiometricPrompt` |
| Android 8 | the system's screen-lock check | the fingerprint reader, with the reason in a toast |
| Windows | Windows Hello, which accepts the Hello PIN | the fingerprint reader, with no dialog |
| Linux | polkit, which often asks for the password | fprintd's fingerprint check, with no dialog |
| Web | `ERR_BIOMETRICS_NOT_AVAILABLE` | the same |

`biometricOnly` is never passed by a passcode, PIN or password. Builds and passes tests in CI. Not yet tried on a real device.

Limits:

- **Linux** without `biometricOnly` needs `polkitActionId`, an action in a policy file the app installs in `/usr/share/polkit-1/actions/`, as `examples/demo/dev.supernsh.biometrics.demo.policy` is. polkit shows that file's message, not the reason: only privileged callers [may replace it](https://www.freedesktop.org/software/polkit/docs/latest/eggdbus-interface-org.freedesktop.PolicyKit1.Authority.html). `canCheckBiometrics` does not mean the prompt will ask for a finger; the system's PAM setup decides.
- **Dialogs with no text.** Windows and Linux show no dialog with `biometricOnly`, so the app says "touch the sensor" itself.
- **Android 8 and 9 screen-lock check.** No call closes it: `stopAuthentication` and a timeout resolve the call, and the screen stays.
- **Android sensor kinds** are the sensors the device has, because Android [does not say which one is enrolled](https://developer.android.com/reference/android/hardware/biometrics/BiometricManager). Below Android 11 the strength is `weak`.
- **Windows with only a face or iris** fails `biometricOnly` with `ERR_BIOMETRICS_NOT_AVAILABLE`.
- **Options.** `title`, `subtitle`, `negativeButton`, `biometricStrength` and `sensitiveTransaction` are for Android, `fallbackTitle` and `cancelTitle` for Apple. `stickyAuth` works on Apple and Android. `useErrorDialogs` opens the system settings when nothing is enrolled, on Android, Windows and macOS.
- **The crate declares** `USE_BIOMETRIC` and `USE_FINGERPRINT` on Android and a default `NSFaceIDUsageDescription` on iOS. Set your own wording under `ios.infoPlist` in `nsh.json`, as `examples/demo/nsh.json` does.
- **The web is an unsupported target.** WebAuthn is bound to an origin and a registered credential, so an app that wants it calls it directly.

## The crates it reuses, and why

- [`objc2-local-authentication`](https://crates.io/crates/objc2-local-authentication) 0.3.2 is Apple's `LAContext`.
- [`jni`](https://crates.io/crates/jni) 0.22.4 and [`ndk-context`](https://crates.io/crates/ndk-context) 0.1.1 make the Android calls over JNI.
- [`windows`](https://crates.io/crates/windows) 0.62.2 makes the Windows Hello and Biometric Framework calls.
- [`zbus`](https://crates.io/crates/zbus) 6.2.1 and [`zbus_polkit`](https://crates.io/crates/zbus_polkit) 6.0.0 talk to polkit and fprintd over D-Bus.
- [`tokio`](https://crates.io/crates/tokio), with its `sync` and `time` features, provides the one-shot channel that resolves a call and the timer behind `timeout`.
- [`thiserror`](https://crates.io/crates/thiserror) 2.0.21 derives the error's `Display`.
- `nsh-core`, `nsh-engine` and `nsh-testing` 0.12.0 provide NSH's reactivity, `#[native_module]` and the headless test driver.

Flutter's `local_auth` set the API. `nsh-secure-storage` set the layout, the error codes and the CI.

## What CI does, and what it does not

CI runs on every push to `master` and on pull requests. Every job runs on GitHub's runners.

- **Format**: `cargo fmt --check` for the root crate and `examples/rust-app`.
- **Rust** on Linux, macOS and Windows: Clippy with `-D warnings` over all targets and the test suite for `nsh-biometrics` and `examples/rust-app`. The tests use the fake backend and NSH's headless engine, and run the real platform code where the runner can. The macOS job also runs Clippy for iOS and the iOS simulator.
- **Package**: `scripts/publish-crates.sh verify` and `scripts/check-nsh-add.sh`, which installs the packaged `.crate` into a fresh TSX app with `nsh add --path` and checks all three exports.
- **Cross-check** for Android and wasm: Clippy for each target, which compiles each platform's code.
- **Real services**: polkit on Linux, and the app in `tests/device` on Android emulators (API 27, 30, 34) with a virtual fingerprint and on the iOS simulator with Touch ID.
- **TypeScript**: `nsh check`, `nsh build` with no warnings, and `nsh test` in `examples/tsx-app`, plus `nsh check` in `examples/demo`.
- **Demo**, on `master` only: NSH 0.12.0 is installed with its official installer, `examples/demo` is packaged for macOS, Linux and Windows, each on both x86_64 and arm64, plus the iOS simulator, Android and the web, and the `latest` release is replaced with those nine builds (the downloads in [Try the demo](#try-the-demo)). The Apple builds are added once GitHub has a free Mac; until then the release keeps the previous ones.
- **Pages**, on `master` only: the demo's web build is deployed to GitHub Pages at https://supernsh.github.io/biometrics/, from the same artifact the release takes.

CI has no real sensor and no Windows Hello, and no prompt has been seen on a real device.

## Development

Nothing builds on a developer's machine. Compile, test and package in CI, and read the results with `gh run`. `cargo fmt` is the only local command the repo expects.

## License

MIT, as in `LICENSE`.
