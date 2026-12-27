---
title: Basic unlock screen
summary: A screen that shows availability and unlocks with the system prompt.
---

## Complete screen

The TSX screen reads availability and runs one prompt. The demo app in the repository does the same: [examples/demo/App.tsx](https://github.com/SuperNSH/biometrics/blob/master/examples/demo/App.tsx).

```tsx
import { mount, signal, Text, View } from "nsh";
import { BiometricsError, LocalAuth, useBiometricAvailability } from "nsh-biometrics";

const auth = new LocalAuth();
const result = signal("Not checked yet");

function App() {
  const availability = useBiometricAvailability({ auth });
  const unlock = () => {
    result.set("Waiting for the prompt");
    auth
      .authenticate({
        localizedReason: "Unlock your notes",
        options: { polkitActionId: "com.example.notes.unlock" },
      })
      .then(
        (passed) => result.set(passed ? "Unlocked" : "Not unlocked"),
        (error: unknown) => result.set(error instanceof BiometricsError ? error.code : "unknown error"),
      );
  };

  return (
    <View class="flex-1 gap-4 p-4">
      <Text>{availability.state().status}</Text>
      <Text>{result()}</Text>
      <Text role="button" onPress={unlock}>Authenticate</Text>
    </View>
  );
}

mount(App);
```

A Rust version with an injectable `LocalAuth` and a headless test is in [examples/rust-app](https://github.com/SuperNSH/biometrics/blob/master/examples/rust-app/src/lib.rs).
