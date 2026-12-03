export type BiometricType = "face" | "fingerprint" | "iris" | "strong" | "weak";

export type BiometricStrength = "strong" | "weak";

export interface AuthOptions {
  biometricOnly?: boolean;
  sensitiveTransaction?: boolean;
  stickyAuth?: boolean;
  useErrorDialogs?: boolean;
  title?: string;
  subtitle?: string;
  negativeButton?: string;
  fallbackTitle?: string;
  cancelTitle?: string;
  biometricStrength?: BiometricStrength;
  polkitActionId?: string;
  timeoutMs?: number;
}
