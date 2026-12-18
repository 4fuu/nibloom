import { expect, open, test, type App } from "nsh/test";

const INITIAL =
  "alpha beta gamma\none two three\nfoo bar baz\nline four\nline five\nline six\n";

async function docIs(app: App, expected: string) {
  const json = JSON.stringify(expected);
  await app.waitUntil(() => app.texts().includes(json));
}

async function metaIs(app: App, parts: string[]) {
  await app.waitUntil(() => {
    const meta = app.texts().find((text) => text.startsWith("mode="));
    return meta !== undefined && parts.every((part) => meta.includes(part));
  });
}

async function probeIs(app: App, expected: string) {
  await app.press("id:btn-probe");
  const json = JSON.stringify(expected);
  await app.waitUntil(() => app.texts().includes(json));
}

async function pressKeys(app: App, keys: string[]) {
  for (const key of keys) await app.keyboard.press(key);
}

test("normal-mode keys and input methods never insert characters", async () => {
  const app = await open("./Vim.tsx", { platform: "linux", width: 1000, height: 700 });
  await docIs(app, INITIAL);
  await metaIs(app, ["mode=normal", "rev=0", "dirty=false", "sel=0:0-0:0"]);
  await app.press("id:btn-focus");

  // Printable keys that are motions/commands must not reach the editor's
  // text input: no characters are inserted and the mode stays normal.
  await pressKeys(app, ["w", "b", "e", "j", "k", "0", "shift+4", "g", "g", "l", "h"]);
  await docIs(app, INITIAL);
  await metaIs(app, ["mode=normal"]);
  await probeIs(app, INITIAL);

  // `i` enters insert mode without typing the letter i.
  await pressKeys(app, ["g", "g", "i"]);
  await metaIs(app, ["mode=insert"]);
  await docIs(app, INITIAL);
  await app.keyboard.press("escape");
  await metaIs(app, ["mode=normal"]);
  await docIs(app, INITIAL);

  // An input method cannot compose into the read-only normal-mode editor:
  // the test input API refuses, and the document and editor stay unchanged.
  await expect(app.compose("id:vim-editor", "nihao")).rejects.toThrow("not editable");
  await expect(app.type("id:vim-editor", "zz")).rejects.toThrow("not editable");
  await docIs(app, INITIAL);
  await probeIs(app, INITIAL);

  // In insert mode the native input is editable: composition is accepted
  // (preedit does not change the value; ending without commit leaves no
  // text), and typed/committed text flows through onChange into Rust.
  await pressKeys(app, ["g", "g", "i"]);
  await metaIs(app, ["mode=insert"]);
  await app.compose("id:vim-editor", "nihao");
  await docIs(app, INITIAL);
  await app.compose("id:vim-editor", "");
  await docIs(app, INITIAL);
  // A keyboard letter in insert mode is not taken by the normal-mode
  // bindings: the native input types it.
  await app.keyboard.press("z");
  const withZ = "z" + INITIAL;
  await docIs(app, withZ);
  // Typed/committed text (including CJK) goes through onChange into Rust.
  await app.type("id:vim-editor", "XY中");
  const typed = "zXY中" + INITIAL;
  await docIs(app, typed);
  // Backspace and Enter are always-bound and applied by the Rust host, not
  // by the editor's own editing commands.
  await app.keyboard.press("backspace");
  await docIs(app, "zXY" + INITIAL);
  await app.keyboard.press("enter");
  const edited = "zXY\n" + INITIAL;
  await docIs(app, edited);
  await app.keyboard.press("escape");
  await metaIs(app, ["mode=normal"]);
  await probeIs(app, edited);
});

test("winc-vim drives the Rust document end to end", async () => {
  const app = await open("./Vim.tsx", { platform: "linux", width: 1000, height: 700 });
  await docIs(app, INITIAL);
  await app.press("id:btn-focus");

  // ciw, type text, Escape
  await pressKeys(app, ["c", "i", "w"]);
  await metaIs(app, ["mode=insert", "rev=1"]);
  const afterCi = " beta gamma\none two three\nfoo bar baz\nline four\nline five\nline six\n";
  await docIs(app, afterCi);
  await app.type("id:vim-editor", "first");
  const afterChange =
    "first beta gamma\none two three\nfoo bar baz\nline four\nline five\nline six\n";
  await docIs(app, afterChange);
  await app.keyboard.press("escape");
  await metaIs(app, ["mode=normal"]);

  // . repeats the change on beta
  await pressKeys(app, ["w", "."]);
  const afterDot =
    "first first gamma\none two three\nfoo bar baz\nline four\nline five\nline six\n";
  await docIs(app, afterDot);
  await metaIs(app, ["mode=normal"]);

  // u and Ctrl-R through the Host
  await app.keyboard.press("u");
  await docIs(app, afterChange);
  await app.keyboard.press("ctrl+r");
  await docIs(app, afterDot);

  // Visual-block delete on lines 1-2, columns 0-2
  await pressKeys(app, ["g", "g", "j", "ctrl+v", "j", "l", "l", "x"]);
  const afterBlock =
    "first first gamma\n two three\n bar baz\nline four\nline five\nline six\n";
  await docIs(app, afterBlock);
  await metaIs(app, ["mode=normal"]);
  await probeIs(app, afterBlock);

  // Fold lines 3-4 and move over the folded line
  await app.press("id:btn-fold");
  await metaIs(app, ["folded=3-4"]);
  await pressKeys(app, ["g", "g", "2", "j"]);
  await metaIs(app, ["sel=2:0-2:0"]);
  await app.keyboard.press("j");
  await metaIs(app, ["sel=3:0-3:0"]);
  await app.keyboard.press("j");
  await metaIs(app, ["sel=5:0-5:0"]);
  await probeIs(app, afterBlock);
});
