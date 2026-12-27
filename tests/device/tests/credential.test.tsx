import { open, test } from "nsh/test";

test(
  "the screen lock passes a prompt that allows it",
  async () => {
    const app = await open("../App.tsx");
    await app.press("id:any");
    await app.waitFor("text:result 1 true", { timeout: 90000 });
  },
  180000,
);
