import { open, test } from "nsh/test";

test(
  "a screen lock without a fingerprint is supported and not enrolled",
  async () => {
    const app = await open("../App.tsx");
    await app.press("id:read");
    await app.waitFor("text:availability supported=true enrolled=false list=none", { timeout: 30000 });
    await app.press("id:biometric");
    await app.waitFor("text:result 1 ERR_BIOMETRICS_NOT_ENROLLED", { timeout: 30000 });
  },
  180000,
);
