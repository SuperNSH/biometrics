# Decisions

Each entry says what was chosen and why. `docs/parity.md` lists what each API does on each platform.

## The library owns each platform's prompt

`robius-authentication` has no cancel, falls back to the account password on Windows, and does not report enrollment or permanent lockout on Android. So the library calls `LAContext`, `BiometricPrompt`, Windows Hello, the Windows Biometric Framework, polkit and fprintd itself. `stopAuthentication`, a dropped call and a timeout close the prompt.

`biometricOnly` is never passed by a passcode, PIN or password. Windows Hello always allows a PIN, so Windows verifies the fingerprint through the Biometric Framework instead, and a machine with only a face fails with `NOT_AVAILABLE`. polkit cannot exclude the password, so Linux verifies through fprintd.

## One gate per process, and an answer frees it

`LocalAuth::new()` returns one shared handle per process. `with_backend` gives a handle its own gate, for tests and fakes. The gate is busy from the start of a call until the call is resolved by the platform, a cancel, a drop or a timeout. A late answer is dropped.

## A timeout is opt-in

`timeout` on `AuthOptions` races the platform answer against a tokio timer. When the timer wins, the prompt is closed, the call resolves `ERR_BIOMETRICS_TIMEOUT` and the gate is free. On `wasm32` the timer is compiled out, and the TypeScript layer runs its own.

A `timeout` of zero is `ERR_BIOMETRICS_INVALID_ARGUMENT`, refused before the gate is claimed, like an empty reason.

## `Ok(false)` is an answer, and a cancel is an error

`Ok(false)` covers a failed match or a declined prompt, since the user chose that outcome. A user cancel, a system cancel and an app cancel are `ERR_BIOMETRICS_CANCELLED`. This is the split `local_auth` makes, with the cancel as a code instead of an exception, as the brief's error list asks.

## Error codes

The brief's ten codes are in `error.rs`, with two additions: `ERR_BIOMETRICS_INVALID_ARGUMENT`, for an empty reason and for a Linux call with no polkit action, and `ERR_BIOMETRICS_TIMEOUT`, for the opt-in `timeout`. Without the first, those cases would have to be reported as `ERR_BIOMETRICS_BACKEND`, which says something false about the platform.

The platform's own error number is kept in `status`, in Rust and in TSX.

## Availability is a signal that wakes only on change

`use_biometric_availability()` holds one `Signal<AvailabilityState>`. The signal compares by equality, so a read that gives the same answer does not run a binding again. The read starts when the owner starts and again each time `lifecycle()` becomes `Active`, because enrollment can change in the system settings while the app is away. A new check drops an older one still in flight. The owner going drops the task, and a `refresh` on the handle that escaped it does nothing, on either side of the library.

## The web read treats a missing `lifecycle` as active

NSH 0.4.0's web runtime shipped no `lifecycle` accessor, so a TS import of `lifecycle` from `"nsh"` stayed `undefined` there and the packaged web app crashed at mount. NSH 0.5's and 0.6.0's web runtime export it from `"nsh"` (`nsh-platform-web/web/nsh.js` in v0.6.0) and follow the page's visibility, so the foreground re-check runs on the web too. The TypeScript read still treats a missing `lifecycle` as `"active"`, which costs nothing and keeps an older runtime from crashing. The Rust read reads the engine's own lifecycle.

## Apple availability through LAContext

Each query and each prompt uses a fresh `LAContext`, since a used one can skip the prompt.

## Apple availability gates on enrollment

`available_biometrics` reports a kind only when a biometric is enrolled. The biometrics-only `canEvaluatePolicy` query is the gate: with nothing enrolled, it fails and the answer is empty. This matches `local_auth`.

## Android: the application context, not the Activity

NSH stores the VM and the application context in `ndk_context`. `BiometricPrompt` takes any `Context` and is a system dialog. Two small Java classes receive the callbacks, compiled by `build.rs` and loaded from memory, because a native thread cannot find app classes by name.

Android 8 has no `BiometricPrompt`: `biometricOnly` uses `FingerprintManager` with the reason in a toast, and other calls open the screen-lock check.

## Windows: the blocking call uses windows-future's `join`

`CheckAvailabilityAsync` returns an `IAsyncOperation`. Waiting for it needs `join()`, which `windows-future` provides only with its `std` feature.

## Windows: COM initialization is balanced

The Windows calls need COM initialized on the thread that runs them. The library initializes the Windows Runtime with `RoInitialize`, and a guard calls `RoUninitialize` on drop, so the thread is left as it found it. When `RoInitialize` answers `RPC_E_CHANGED_MODE`, another library initialized the thread in a different apartment, and the release is skipped: this library did not do the initialize.

## Linux: polkit and fprintd

- `is_device_supported` is true when polkit answers on the system bus or fprintd has a finger. polkit does not say whether an agent will answer, so a prompt with no agent fails when it runs, with `ERR_BIOMETRICS_NOT_AVAILABLE`.
- `can_check_biometrics` asks fprintd for the calling user's fingers. No fprintd is not an error.
- Without `biometricOnly`, `authenticate` needs `polkit_action_id`. There is no default, since one would ask for an unrelated privilege.

## An empty polkit action is refused like a missing one

`polkit_action_id` that is empty or only whitespace gets `ERR_BIOMETRICS_INVALID_ARGUMENT`, like a missing one. Neither names an action for polkit to check.

## Web: reported as unsupported

The web has no API that verifies the user: WebAuthn is a ceremony bound to an origin and a registered credential, not a prompt a library can call, and the platform-authenticator check only says whether WebAuthn could run, not whether this library can do anything. The first release answered availability with that check, which set a trap — `can_check_biometrics` was `true` while `authenticate` always failed — so the web now reports what the library can do: nothing. Every availability answer is false, `authenticate` returns `ERR_BIOMETRICS_NOT_AVAILABLE`, and the web module is the same unsupported backend any other target without a prompt gets. An app that wants WebAuthn calls it directly; the check is one line and the ceremony is the app's anyway.

The `wasm-bindgen`, `wasm-bindgen-futures` and `js-sys` dependencies are gone with the check.

## iOS needs an Info.plist key, and the app sets it

Apple requires `NSFaceIDUsageDescription` for Face ID. NSH 0.4.0 rejected an `ios` key in `nsh.json`; NSH 0.5 and 0.6.0 take `ios.infoPlist` (`nsh-cli/src/package.rs`) and write its keys into the package's `Info.plist`. The demo sets the key there. A library cannot write an app's `Info.plist` itself, so each app adds its own wording.

## Options a platform cannot apply are accepted

A platform ignores an option it has no control for. `README.md` says which platform uses which.

## The TypeScript gate mirrors the Rust gate

`LocalAuth` in TypeScript gates calls the same way: one prompt at a time, the answer resolves the call once, and `stopAuthentication` resolves the pending call with `ERR_BIOMETRICS_CANCELLED` and leaves the gate closed until the backend answers. JavaScript has no owner that can go, so the TypeScript side has no drop-to-cancel. A component that unmounts should call `stopAuthentication`.

`useBiometricAvailability` has the same change rule as the Rust read, and `lifecycle()` drives the foreground check.

## The native module exposes a plain class

`NativeLocalAuth` is a `#[class]` whose async members reject with a `code`. Values are plain: booleans, strings and a list of kind names. The prompt and the device stay on the Rust side. `to_auth_options` refuses a strength it does not know, with `ERR_BIOMETRICS_INVALID_ARGUMENT`.

## Tests run where the sensor is not

- `tests/auth.rs` runs `LocalAuth` through `FakeBackend` on every runner, covering the gate, cancel, drop, each code and each start failure.
- `tests/availability.rs` runs the reactive read on `Headless`, with a manual clock. It covers change-only wakes, the foreground re-check, a background pause and a failed check.
- `examples/rust-app/tests/app.rs` exercises the Rust example on `Headless` with `FakeBackend`.
- The platform code mappings have unit tests in `src/platform/codes.rs`.
- `tests/linux.rs`, `tests/linux_polkit.rs` and `tests/windows.rs` run the real platform code, and `tests/device` runs on Android emulators and the iOS simulator.
- The TypeScript tests in `examples/tsx-app/tests/` use `memoryBackend`, so the gate and the availability read run without the native crate's answers.

## The web demo deploys to GitHub Pages

NSH's web build is static with relative asset paths, so it serves from the `/biometrics/` subpath a project page gets. CI deploys the `demo-web` artifact, the same tarball the `latest` release takes, rather than building the demo twice. Pages is set to be served by the workflow (`build_type: workflow`) in the repo settings once, because `configure-pages` v6 no longer turns Pages on with `GITHUB_TOKEN`.

## Versions

Each direct dependency is the newest stable release on crates.io on 2026-11-07, as `docs/brief.md` asks, with two pins that a newer release would break:

- `windows-future` is 0.3.2, the version `windows` 0.62.2 resolves. A different version would give a different `IAsyncOperation` type.

The web once pinned `wasm-bindgen` to `=0.2.129`, the release `nsh` 0.4.0 runs; the pins left with the WebAuthn check the web module no longer makes.
