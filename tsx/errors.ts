export type BiometricsErrorCode =
  | "ERR_BIOMETRICS_NOT_AVAILABLE"
  | "ERR_BIOMETRICS_NOT_ENROLLED"
  | "ERR_BIOMETRICS_LOCKED_OUT"
  | "ERR_BIOMETRICS_PERMANENTLY_LOCKED_OUT"
  | "ERR_BIOMETRICS_PASSCODE_NOT_SET"
  | "ERR_BIOMETRICS_CANCELLED"
  | "ERR_BIOMETRICS_TIMEOUT"
  | "ERR_BIOMETRICS_IN_PROGRESS"
  | "ERR_BIOMETRICS_NO_ACTIVITY"
  | "ERR_BIOMETRICS_BACKEND"
  | "ERR_BIOMETRICS_INVALID_ARGUMENT";

const MESSAGES: Record<BiometricsErrorCode, string> = {
  ERR_BIOMETRICS_NOT_AVAILABLE: "Biometrics and device credentials are not available on this device.",
  ERR_BIOMETRICS_NOT_ENROLLED: "No biometric is enrolled. Add one in the system settings.",
  ERR_BIOMETRICS_LOCKED_OUT: "Too many failed attempts. Try again later or use the device passcode.",
  ERR_BIOMETRICS_PERMANENTLY_LOCKED_OUT:
    "Biometrics are locked. Sign in with the device passcode to unlock them.",
  ERR_BIOMETRICS_PASSCODE_NOT_SET: "Set a device passcode in the system settings first.",
  ERR_BIOMETRICS_CANCELLED: "The authentication was cancelled.",
  ERR_BIOMETRICS_TIMEOUT: "The authentication timed out. Try again.",
  ERR_BIOMETRICS_IN_PROGRESS: "Another authentication is already running. Wait for it to finish.",
  ERR_BIOMETRICS_NO_ACTIVITY: "There is no screen to show the prompt on right now.",
  ERR_BIOMETRICS_BACKEND: "The platform's authentication service failed.",
  ERR_BIOMETRICS_INVALID_ARGUMENT: "An argument is empty or not allowed on this platform.",
};

const KNOWN = new Set<string>(Object.keys(MESSAGES));

export class BiometricsError extends Error {
  readonly code: BiometricsErrorCode;
  readonly status?: number;

  constructor(code: BiometricsErrorCode, status?: number) {
    super(MESSAGES[code]);
    this.name = "BiometricsError";
    this.code = code;
    this.status = status;
  }
}

export function biometricsError(code: BiometricsErrorCode, status?: number): BiometricsError {
  return new BiometricsError(code, status);
}

export function asBiometricsError(error: unknown): BiometricsError {
  if (error instanceof BiometricsError) return error;
  const raw = (error ?? {}) as { code?: unknown; message?: unknown; status?: unknown };
  const status = typeof raw.status === "number" ? raw.status : undefined;
  const code = typeof raw.code === "string" ? raw.code : "";
  const message = typeof raw.message === "string" ? raw.message : "";
  if (code === "ERR_NSH_HOST_ERROR") {
    const named = /^(ERR_BIOMETRICS_[A-Z_]+): /.exec(message)?.[1];
    return named !== undefined && KNOWN.has(named)
      ? biometricsError(named as BiometricsErrorCode)
      : biometricsError("ERR_BIOMETRICS_BACKEND");
  }
  return biometricsError(KNOWN.has(code) ? (code as BiometricsErrorCode) : "ERR_BIOMETRICS_BACKEND", status);
}
