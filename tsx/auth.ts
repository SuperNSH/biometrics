import type { AuthBackend } from "./backend";
import { asBiometricsError, biometricsError, type BiometricsError } from "./errors";
import { rustBackend } from "./rust";
import type { AuthOptions, BiometricType } from "./options";

export interface AuthenticateArgs {
  localizedReason: string;
  options?: AuthOptions;
}

type Outcome = { ok: true; value: boolean } | { ok: false; error: BiometricsError };

export class LocalAuth {
  private readonly backend: AuthBackend;
  private holder: object | null = null;
  private waiting: ((outcome: Outcome) => void) | null = null;

  constructor(options: { backend?: AuthBackend } = {}) {
    this.backend = options.backend ?? rustBackend();
  }

  isDeviceSupported(): Promise<boolean> {
    return this.backend.isDeviceSupported();
  }

  canCheckBiometrics(): Promise<boolean> {
    return this.backend.canCheckBiometrics();
  }

  getAvailableBiometrics(): Promise<BiometricType[]> {
    return this.backend.getAvailableBiometrics();
  }

  authenticate({ localizedReason, options = {} }: AuthenticateArgs): Promise<boolean> {
    if (localizedReason.trim() === "" || (options.timeoutMs !== undefined && !(options.timeoutMs > 0))) {
      return Promise.reject(biometricsError("ERR_BIOMETRICS_INVALID_ARGUMENT"));
    }
    if (this.holder !== null) {
      return Promise.reject(biometricsError("ERR_BIOMETRICS_IN_PROGRESS"));
    }
    const call = {};
    this.holder = call;
    return new Promise<boolean>((resolve, reject) => {
      let settled = false;
      let timer: ReturnType<typeof setTimeout> | null = null;
      const settle = (outcome: Outcome) => {
        if (settled) return;
        settled = true;
        if (timer !== null) clearTimeout(timer);
        if (this.waiting === settle) this.waiting = null;
        if (outcome.ok) resolve(outcome.value);
        else reject(outcome.error);
      };
      this.waiting = settle;
      if (options.timeoutMs !== undefined) {
        timer = setTimeout(() => {
          if (this.holder === call) {
            this.holder = null;
            this.waiting = null;
            void this.close();
          }
          settle({ ok: false, error: biometricsError("ERR_BIOMETRICS_TIMEOUT") });
        }, options.timeoutMs);
      }
      let prompt: Promise<boolean>;
      try {
        prompt = this.backend.authenticate(localizedReason, options);
      } catch (error: unknown) {
        prompt = Promise.reject(error);
      }
      const free = () => {
        if (this.holder === call) this.holder = null;
      };
      prompt.then(
        (value) => {
          free();
          settle({ ok: true, value });
        },
        (error: unknown) => {
          free();
          settle({ ok: false, error: asBiometricsError(error) });
        },
      );
    });
  }

  private async close(): Promise<void> {
    try {
      await this.backend.stopAuthentication();
    } catch {
      return;
    }
  }

  async stopAuthentication(): Promise<boolean> {
    const busy = this.holder !== null;
    const waiting = this.waiting;
    this.waiting = null;
    waiting?.({ ok: false, error: biometricsError("ERR_BIOMETRICS_CANCELLED") });
    if (busy) await this.backend.stopAuthentication();
    return busy;
  }
}
