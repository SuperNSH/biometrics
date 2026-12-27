import { open, test } from "nsh/test";

test(
  "a device with nothing set up answers without an error",
  async () => {
    const app = await open("../App.tsx");
    await app.press("id:read");
    await app.waitFor("text:availability supported=false enrolled=false list=none", { timeout: 30000 });
    await app.press("id:biometric");
    await app.waitFor("text:result 1 ERR_BIOMETRICS_NOT_ENROLLED", { timeout: 30000 });
    await app.press("id:any");
    await app.waitFor("text:result 2 ERR_BIOMETRICS_PASSCODE_NOT_SET", { timeout: 30000 });
  },
  180000,
);
