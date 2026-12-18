// Smoke test of the windowed demo app: it opens the generated demo file,
// shows a window of it, jumps to the middle and end, and switches between
// NSH's built-in Rust highlighter and the Winc adapter.
import { expect, open, test } from "nsh/test";

test(
  "app",
  async () => {
    const app = await open("./App.tsx", { width: 1280, height: 800 });
    await app.waitFor("text:/windowed document/", { timeout: 30000 });
    await app.waitFor("text:/lines 1–400 of/", { timeout: 10000 });
    expect(app.shows("text:/language=rust /")).toBe(true);

    await app.press("Middle");
    await app.waitFor("text:/jumped to middle/", { timeout: 10000 });
    const range = app.texts().find((t) => t.startsWith("lines "));
    expect(range).toBe("lines 56060–56459 of 112519 · jumped to middle");

    await app.press("End");
    await app.waitFor("text:/jumped to end/", { timeout: 10000 });

    await app.press("Winc");
    await app.waitFor("text:/highlighting with rust-winc/", { timeout: 10000 });
    expect(app.shows("text:/language=rust-winc /")).toBe(true);

    await app.press("Top");
    await app.waitFor("text:/jumped to top/", { timeout: 10000 });
    expect(app.shows("text:/lines 1–400 of/")).toBe(true);
  },
  120000,
);
