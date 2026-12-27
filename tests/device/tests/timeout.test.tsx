import { open, test } from "nsh/test";

test(
  "a timeout closes the prompt",
  async () => {
    const app = await open("../App.tsx");
    await app.press("id:short");
    await app.waitFor("text:result 1 ERR_BIOMETRICS_TIMEOUT", { timeout: 30000 });
    await app.wait(15000);
  },
  180000,
);
