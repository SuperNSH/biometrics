import { open, test } from "nsh/test";

test(
  "stop closes the prompt and the next one works",
  async () => {
    const app = await open("../App.tsx");
    await app.press("id:biometric");
    await app.wait(3000);
    await app.press("id:stop");
    await app.waitFor("text:result 1 ERR_BIOMETRICS_CANCELLED", { timeout: 10000 });
    await app.wait(20000);
    await app.press("id:biometric");
    await app.waitFor("text:result 2 true", { timeout: 60000 });
  },
  180000,
);
