import { expect, open, test } from "nsh/test";

test(
  "an enrolled finger is listed and passes the prompt",
  async () => {
    const app = await open("../App.tsx");
    await app.press("id:read");
    await app.waitFor("text:/^availability supported=true enrolled=true list=.*(fingerprint|face)/", { timeout: 30000 });
    await app.press("id:biometric");
    await app.waitFor("text:result 1 true", { timeout: 60000 });
  },
  180000,
);
