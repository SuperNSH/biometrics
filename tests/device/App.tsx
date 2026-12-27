import { mount, signal, Text, View } from "nsh";
import { asBiometricsError, type AuthOptions, LocalAuth } from "nsh-biometrics";

const auth = new LocalAuth();
const availability = signal("availability none");
const result = signal("result none");
const stopped = signal("stopped none");
let calls = 0;

async function read() {
  try {
    const supported = await auth.isDeviceSupported();
    const enrolled = await auth.canCheckBiometrics();
    const list = await auth.getAvailableBiometrics();
    availability.set(`availability supported=${supported} enrolled=${enrolled} list=${list.join(",") || "none"}`);
  } catch (error) {
    availability.set(`availability error=${asBiometricsError(error).code}`);
  }
}

async function authenticate(options: AuthOptions) {
  const call = ++calls;
  result.set(`result ${call} pending`);
  try {
    const passed = await auth.authenticate({ localizedReason: "Device test", options });
    result.set(`result ${call} ${passed}`);
  } catch (error) {
    result.set(`result ${call} ${asBiometricsError(error).code}`);
  }
}

function Button(props: { id: string; onPress: () => void }) {
  return (
    <Text testID={props.id} role="button" onPress={props.onPress} class="rounded-(--radius) bg-muted px-3 py-3">
      {props.id}
    </Text>
  );
}

function App() {
  return (
    <View class="flex-1 gap-3 p-4">
      <Text class="text-foreground">{availability()}</Text>
      <Text class="text-foreground">{result()}</Text>
      <Text class="text-foreground">{stopped()}</Text>
      <Button id="read" onPress={() => void read()} />
      <Button id="biometric" onPress={() => void authenticate({ biometricOnly: true, timeoutMs: 60000 })} />
      <Button id="short" onPress={() => void authenticate({ biometricOnly: true, timeoutMs: 6000 })} />
      <Button id="any" onPress={() => void authenticate({ timeoutMs: 60000 })} />
      <Button id="stop" onPress={() => void auth.stopAuthentication().then((was) => stopped.set(`stopped ${was}`))} />
    </View>
  );
}

mount(App);
