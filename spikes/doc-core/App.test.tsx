import { expect, open, test } from "nsh/test";

test("the doc-core app opens with the Rust document", async () => {
  const app = await open("./App.tsx", { platform: "linux" });
  await app.waitFor("id:doc-text");
  expect(app.texts()).toContain(JSON.stringify("alpha\nbeta\ngamma\n"));
});
