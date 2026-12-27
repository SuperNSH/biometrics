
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
