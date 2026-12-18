import { open, test } from "nsh/test";

test("the app opens", async () => {
  const app = await open("./App.tsx");
  await app.waitFor("text:winc-nsh");
});
