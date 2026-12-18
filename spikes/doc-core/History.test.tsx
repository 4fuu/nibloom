import { expect, open, test, type App } from "nsh/test";

const INITIAL = "alpha\nbeta\ngamma\n";

async function docIs(app: App, expected: string) {
  const json = JSON.stringify(expected);
  await app.waitUntil(() => app.texts().includes(json));
}

async function metaIs(app: App, expected: string) {
  await app.waitUntil(() => app.texts().includes(expected));
}

async function probeIs(app: App, expected: string) {
  await app.press("id:btn-probe");
  const json = JSON.stringify([expected, expected]);
  await app.waitUntil(() => app.texts().includes(json));
}

test("rust owns one logical history across both editor views", async () => {
  const app = await open("./App.tsx", { platform: "linux", width: 1000, height: 700 });
  await docIs(app, INITIAL);
  await metaIs(app, "rev=0 dirty=false active=a note=");

  // Alternate edits in the two panes; one Rust document, one history.
  await app.press("id:btn-caret-a");
  await app.type("id:pane-a", "A");
  await docIs(app, "A" + INITIAL);
  await app.press("id:btn-caret-b");
  await app.type("id:pane-b", "B");
  await docIs(app, "BA" + INITIAL);
  await app.press("id:btn-caret-a");
  await app.type("id:pane-a", "C");
  await docIs(app, "CBA" + INITIAL);
  await metaIs(app, "rev=3 dirty=true active=a note=");
  await probeIs(app, "CBA" + INITIAL);

  // Independent selections in the two views.
  await app.press("id:btn-select-a");
  await app.press("id:btn-select-b");
  await app.waitUntil(() => app.texts().includes("a=2:1-2:4") && app.texts().includes("b=1:2-2:3"));

  // A whole-text replacement, as a formatter does: one Rust history step.
  await app.press("id:btn-format");
  await docIs(app, "CBA" + INITIAL.toUpperCase());
  await metaIs(app, "rev=4 dirty=true active=a note=");
  await probeIs(app, "CBA" + INITIAL.toUpperCase());
  expect(app.texts()).toContain("a=2:1-2:4");
  expect(app.texts()).toContain("b=1:2-2:3");

  // Undo from pane B through the intercepted shortcut: undoes the formatter
  // in the one Rust history, both panes show the same text. Selections in
  // both panes stay independent (same-length replacement here).
  await app.press("id:btn-focus-b");
  await metaIs(app, "rev=4 dirty=true active=b note=");
  await app.keyboard.press("ctrl+z");
  await docIs(app, "CBA" + INITIAL);
  await metaIs(app, "rev=5 dirty=true active=b note=");
  await probeIs(app, "CBA" + INITIAL);
  expect(app.texts()).toContain("a=2:1-2:4");
  expect(app.texts()).toContain("b=1:2-2:3");

  // Redo from pane A (one logical Rust history), then undo from A: still
  // both panes identical, selections untouched by the other pane's undo.
  await app.press("id:btn-focus-a");
  await app.keyboard.press("ctrl+shift+z");
  await docIs(app, "CBA" + INITIAL.toUpperCase());
  await metaIs(app, "rev=6 dirty=true active=a note=");
  await probeIs(app, "CBA" + INITIAL.toUpperCase());
  expect(app.texts()).toContain("a=2:1-2:4");
  expect(app.texts()).toContain("b=1:2-2:3");
  await app.keyboard.press("ctrl+z");
  await docIs(app, "CBA" + INITIAL);
  await metaIs(app, "rev=7 dirty=true active=a note=");

  // One logical undo sequence: from B remove C; from A remove B and A.
  await app.press("id:btn-focus-b");
  await app.keyboard.press("ctrl+z");
  await docIs(app, "BA" + INITIAL);
  await metaIs(app, "rev=8 dirty=true active=b note=");

  await app.press("id:btn-focus-a");
  await metaIs(app, "rev=8 dirty=true active=a note=");
  await app.keyboard.press("ctrl+z");
  await docIs(app, "A" + INITIAL);
  await metaIs(app, "rev=9 dirty=true active=a note=");
  await app.keyboard.press("ctrl+z");
  await docIs(app, INITIAL);
  await metaIs(app, "rev=10 dirty=false active=a note=");
  await probeIs(app, INITIAL);

  // Redo from either pane continues the same Rust history.
  await app.press("id:btn-focus-b");
  await app.keyboard.press("ctrl+shift+z");
  await docIs(app, "A" + INITIAL);
  await metaIs(app, "rev=11 dirty=true active=b note=");
  await probeIs(app, "A" + INITIAL);
});

test("naive two-editor history diverges", async () => {
  const app = await open("./Naive.tsx", { platform: "linux", width: 1000, height: 700 });
  await docIs(app, INITIAL);
  await app.press("id:btn-caret-a");
  await app.type("id:pane-a", "A");
  await docIs(app, "A" + INITIAL);
  await app.press("id:btn-caret-b");
  await app.type("id:pane-b", "B");
  await docIs(app, "BA" + INITIAL);
  await app.press("id:btn-caret-a");
  await app.type("id:pane-a", "C");
  await docIs(app, "CBA" + INITIAL);
  await app.press("id:btn-select-a");
  await app.press("id:btn-select-b");
  await app.press("id:btn-format");
  await docIs(app, "CBA" + INITIAL.toUpperCase());
  await app.press("id:btn-focus-b");
  await app.keyboard.press("ctrl+z");
  await docIs(app, "CBA" + INITIAL);
  await probeIs(app, "CBA" + INITIAL);
  // Undo in pane A, whose own history still holds pane B's edit as a value
  // replacement: it goes back to the formatted text instead of removing C.
  await app.press("id:btn-focus-a");
  await app.keyboard.press("ctrl+z");
  await docIs(app, "CBA" + INITIAL.toUpperCase());
  await probeIs(app, "CBA" + INITIAL.toUpperCase());
  expect(app.texts().includes(JSON.stringify("CBA" + INITIAL.toUpperCase()))).toBe(true);
  expect(app.texts()).not.toContain(JSON.stringify("BA" + INITIAL));
});

test("programmatic setValue and edit are recorded in the Editor's own history", async () => {
  const PROBE_INITIAL = "one\ntwo\n";
  const app = await open("./Probe.tsx", { platform: "linux" });
  await app.waitFor("id:probe-value");
  expect(app.texts()).toContain(JSON.stringify(PROBE_INITIAL));
  await app.press("id:btn-read");
  await app.waitUntil(() => app.texts().includes("canUndo=false canRedo=false"));

  // setValue replaces the text as an undoable step.
  await app.press("id:btn-set-value");
  await app.waitUntil(() => app.texts().includes(JSON.stringify("ONE\nTWO\n")));
  await app.press("id:btn-read");
  await app.waitUntil(() => app.texts().includes("canUndo=true canRedo=false"));
  await app.press("id:btn-undo");
  await app.waitUntil(() => app.texts().includes(JSON.stringify(PROBE_INITIAL)));
  await app.press("id:btn-read");
  await app.waitUntil(() => app.texts().includes("canUndo=false canRedo=true"));

  // edit() applies edits as one undoable step too.
  await app.press("id:btn-edit");
  await app.waitUntil(() => app.texts().includes(JSON.stringify("ONE\ntwo\n")));
  await app.press("id:btn-read");
  await app.waitUntil(() => app.texts().includes("canUndo=true canRedo=false"));
  await app.press("id:btn-undo");
  await app.waitUntil(() => app.texts().includes(JSON.stringify(PROBE_INITIAL)));
});
