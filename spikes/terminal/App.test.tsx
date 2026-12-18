import { expect, open, test } from "nsh/test";
import type { App } from "nsh/test";

const includes = (app: App, needle: string) => app.texts().join("").includes(needle);

async function runLine(app: App, line: string) {
  await app.press("label:Shell");
  await app.type("label:Shell", `${line}\n`);
}

test("route A runs a real shell, renders Unicode, titles and exits", async () => {
  const app = await open("./App.tsx", { width: 900, height: 640, platform: "linux" });
  await app.waitFor("Terminal spike");

  await runLine(app, "printf 'UID%s\\n' A");
  await app.waitUntil(() => includes(app, "UIDA"), { timeout: 15000 });

  await runLine(app, "printf 'U汉字😀%s\\n' OK");
  await app.waitUntil(() => includes(app, "U汉字😀OK"), { timeout: 15000 });

  await runLine(app, "printf '\\033]0;UI-Title-A\\007'");
  await app.waitUntil(() => includes(app, "Title: UI-Title-A"), { timeout: 15000 });

  await runLine(app, "printf 'UIC%s\\n' READY");
  await app.waitUntil(() => includes(app, "UICREADY"), { timeout: 15000 });
  await runLine(app, "sleep 30");
  await app.wait(200);
  await app.keyboard.press("ctrl+c");
  await app.wait(300);
  await runLine(app, "printf 'UIC%s\\n' AFTER");
  await app.waitUntil(() => includes(app, "UICAFTER"), { timeout: 10000 });

  await runLine(app, "exit");
  await app.waitUntil(() => includes(app, "Exited 0"), { timeout: 10000 });
});

test("route B runs the winc-pty helper behind the adapter", async () => {
  const app = await open("./App.tsx", { width: 900, height: 640, platform: "linux" });
  await app.waitFor("Terminal spike");

  await app.press("id:route-winc");
  await app.waitUntil(() => includes(app, "Route B: winc-pty"), { timeout: 5000 });

  await runLine(app, "printf 'UIB%s\\n' OK");
  await app.waitUntil(() => includes(app, "UIBOK"), { timeout: 15000 });

  await runLine(app, "printf 'B汉字😀%s\\n' OK");
  await app.waitUntil(() => includes(app, "B汉字😀OK"), { timeout: 15000 });

  await runLine(app, "printf '\\033]0;UI-Title-B\\007'");
  await app.waitUntil(() => includes(app, "Title: UI-Title-B"), { timeout: 15000 });

  await runLine(app, "printf 'UBC%s\\n' READY");
  await app.waitUntil(() => includes(app, "UBCREADY"), { timeout: 15000 });
  await runLine(app, "sleep 30");
  await app.wait(200);
  await app.keyboard.press("ctrl+c");
  await app.wait(300);
  await runLine(app, "printf 'UBC%s\\n' AFTER");
  await app.waitUntil(() => includes(app, "UBCAFTER"), { timeout: 10000 });

  await runLine(app, "exit");
  await app.waitUntil(() => includes(app, "Exited 0"), { timeout: 10000 });

  await app.press("id:route-pty");
  await app.waitUntil(() => includes(app, "Route A: raw pseudo-terminal"), { timeout: 5000 });
});
