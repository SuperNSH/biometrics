import { open, test } from "nsh/test";

test(
  "a simulator with no biometric enrolled says so",
  async () => {
    const app = await open("../App.tsx");
    await app.press("id:read");
    await app.waitFor("text:/^availability supported=(true|false) enrolled=false list=none$/", { timeout: 30000 });
    await app.press("id:biometric");
    await app.waitFor("text:result 1 ERR_BIOMETRICS_NOT_ENROLLED", { timeout: 30000 });
  },
  180000,
);
