import { mount, signal, Text, View } from "nsh";
import {
  type AvailabilityState,
  type BiometricAvailability,
  LocalAuth,
  memoryBackend,
  useBiometricAvailability,
} from "nsh-biometrics";

const reads = signal(0);
let readCount = 0;
const backend = memoryBackend({
  deviceSupported: true,
  canCheckBiometrics: true,
  biometrics: ["face"],
  onSupportRead: () => {
    readCount += 1;
    reads.set(readCount);
  },
});
const auth = new LocalAuth({ backend });
const mounted = signal(true);
let handle: BiometricAvailability | null = null;

function describe(state: AvailabilityState): string {
  if (state.status === "checking") return "availability checking";
  if (state.status === "failed") return `availability failed ${state.error.code}`;
  const { deviceSupported, canCheckBiometrics, biometrics } = state.availability;
  return `availability supported ${deviceSupported} enrolled ${canCheckBiometrics} ${biometrics.join(",") || "none"}`;
}

function Reader() {
  const availability = useBiometricAvailability({ auth });
  handle = availability;
  let runs = 0;
  const line = () => {
    runs += 1;
    return `${describe(availability.state())} runs ${runs}`;
  };
  return <Text testID="availability" class="text-foreground">{line()}</Text>;
}

function App() {
  return (
    <View class="flex-1 gap-3 p-4">
      <If when={mounted()}>
        <Reader />
      </If>
      <Text testID="reads" class="text-foreground">{`reads ${reads()}`}</Text>
      <Text testID="remove" role="button" onPress={() => backend.setBiometrics([])} class="rounded-(--radius) bg-muted px-3 py-2">
        Remove
      </Text>
      <Text testID="unmount" role="button" onPress={() => mounted.set(false)} class="rounded-(--radius) bg-muted px-3 py-2">
        Unmount
      </Text>
      <Text testID="refresh" role="button" onPress={() => handle?.refresh()} class="rounded-(--radius) bg-muted px-3 py-2">
        Refresh
      </Text>
    </View>
  );
}

mount(App);
