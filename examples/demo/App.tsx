import { mount, signal, Text, View } from "nsh";
import { BiometricsError, LocalAuth, useBiometricAvailability, type AvailabilityState } from "nsh-biometrics";

const auth = new LocalAuth();

const result = signal("Not checked yet");

function explain(error: unknown): string {
  if (!(error instanceof BiometricsError)) return "unknown error";
  const status = error.status === undefined ? "" : ` (platform status ${error.status})`;
  const hint =
    error.code === "ERR_BIOMETRICS_NOT_AVAILABLE"
      ? " On Linux, install dev.supernsh.biometrics.demo.policy in /usr/share/polkit-1/actions/."
      : "";
  return `${error.code}: ${error.message}${status}${hint}`;
}

function describe(state: AvailabilityState): string {
  if (state.status === "checking") return "Checking biometrics";
  if (state.status === "failed") return explain(state.error);
  const found = state.availability;
  const enrolled = found.biometrics.length === 0 ? "none" : found.biometrics.join(", ");
  return `Device supported: ${found.deviceSupported}. Biometrics enrolled: ${found.canCheckBiometrics}. Kinds: ${enrolled}.`;
}

function App() {
  const availability = useBiometricAvailability({ auth });
  const authenticate = () => {
    result.set("Waiting for the prompt");
    auth
      .authenticate({
        localizedReason: "Unlock your notes",
        options: { polkitActionId: "dev.supernsh.biometrics.demo" },
      })
      .then(
        (passed) => result.set(passed ? "Unlocked" : "Not unlocked"),
        (error: unknown) => result.set(explain(error)),
      );
  };
  return (
    <View class="flex-1 gap-4 p-4">
      <Text testID="availability" class="text-foreground">
        {describe(availability.state())}
      </Text>
      <Text testID="result" class="text-foreground">{result()}</Text>
      <Text testID="authenticate" role="button" onPress={authenticate} class="rounded-(--radius) bg-muted px-3 py-2">
        Authenticate
      </Text>
    </View>
  );
}

mount(App);
