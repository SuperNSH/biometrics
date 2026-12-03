import type { AuthOptions, BiometricType } from "./options";

export interface AuthBackend {
  isDeviceSupported(): Promise<boolean>;
  canCheckBiometrics(): Promise<boolean>;
  getAvailableBiometrics(): Promise<BiometricType[]>;
  authenticate(reason: string, options: AuthOptions): Promise<boolean>;
  stopAuthentication(): Promise<boolean>;
}
