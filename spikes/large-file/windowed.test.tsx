// Proves the windowed document on a 1 GiB fixture: open, jump to the middle
// and the end, edit, undo/redo, edge edits, save, and checks that only
// windows cross to JS and peak RSS stays far below the file size.
import { expect, open, test } from "nsh/test";
import { Bench } from "large-file-native";

type Scenario = {
  fixture: string;
  savePath: string;
  resultPath: string;
};

type Metrics = Record<string, unknown>;

const WINDOW_LINES = 400;

async function readJson(path: string): Promise<any> {
  return JSON.parse(Bench.readSmallFile(path));
}

test(
  "windowed",
  async () => {
    const fixtures = Bench.fixturesDir();
    const backup = `${fixtures}/..`;
    const scenario: Scenario = await readJson(`${backup}/windowed-scenario.json`);
    const manifest = await readJson(`${fixtures}/manifest.json`);
    const meta = manifest.files[scenario.fixture];
    const fixture = `${fixtures}/${scenario.fixture}`;
    const totalLines = Number(meta.lines);
    const totalBytes = Number(meta.bytes);

    const app = await open("./windowed.tsx", {
      width: 1280,
      height: 800,
      host: {
        params: {
          path: fixture,
          savePath: scenario.savePath,
          resultPath: scenario.resultPath,
          windowLines: WINDOW_LINES,
        },
      },
    });

    const result = async (): Promise<Metrics> => readJson(scenario.resultPath);

    // Open: index the 1 GiB file, read the first window, mount the Editor.
    await app.press("Open");
    await app.waitFor("text:/^opened$/", { timeout: 120000 });
    let r = await result();
    expect(r.error).toBe(undefined);
    expect(r.windowStartLine).toBe(0);
    expect(r.openTotalLines).toBe(totalLines);
    expect(r.openTotalBytes).toBe(totalBytes);
    expect(Number(r.openMaxJsStringBytes)).toBeLessThanOrEqual(128 * 1024);
    expect(Number(r.openJsBytesReturned)).toBeLessThanOrEqual(512 * 1024);
    expect(Number(r.peakRssKb)).toBeLessThan(512 * 1024);
    expect(Number(r.docOpenMs)).toBeGreaterThan(0);
    expect(Number(r.docOpenMs)).toBeLessThan(30000);
    const firstLine = await Bench.readLineAt(fixture, 0);
    expect(r.anchorLineText).toBe(firstLine);

    // Jump to the middle: window around the middle line; anchor matches the
    // file read independently.
    const middleLine = Math.floor(totalLines / 2);
    await app.press("Middle");
    await app.waitFor("text:/^middle$/", { timeout: 60000 });
    r = await result();
    expect(r.error).toBe(undefined);
    const middleStart = Math.max(0, middleLine - Math.floor(WINDOW_LINES / 2));
    expect(r.middleStartLine).toBe(middleStart);
    expect(r.middleAnchorLine).toBe(middleStart);
    expect(r.middleAnchorText).toBe(await Bench.readLineAt(fixture, middleStart));
    expect(Number(r.middleWindowBytes)).toBeLessThanOrEqual(128 * 1024);
    expect(Number(r.middleWindowMs)).toBeLessThan(5000);
    expect(Number(r.peakRssKb)).toBeLessThan(512 * 1024);

    // Scrolling to the bottom edge of the shown window shifts the window to
    // the next lines, keeping the document position of the caret and the
    // document lines the new window starts at.
    await app.press("Scroll");
    await app.waitFor("text:/^scrolled$/", { timeout: 60000 });
    r = await result();
    expect(r.error).toBe(undefined);
    expect(r.scrollOldStart).toBe(middleStart);
    expect(r.scrollNewStart).toBe(middleStart + 200);
    expect(r.scrollDelta).toBe(200);
    expect(r.scrollAnchorLine).toBe(middleStart + 200);
    expect(r.scrollAnchorText).toBe(await Bench.readLineAt(fixture, middleStart + 200));
    expect(r.scrollCaretDocLine).toBe(middleLine);
    expect(Number(r.scrollWindowBytes)).toBeLessThanOrEqual(128 * 1024);
    expect(Number(r.peakRssKb)).toBeLessThan(512 * 1024);

    // Jump to the end: window ends at the document's last line.
    await app.press("End");
    await app.waitFor("text:/^end$/", { timeout: 60000 });
    r = await result();
    expect(r.error).toBe(undefined);
    const endStart = Math.max(0, totalLines - WINDOW_LINES);
    expect(r.endStartLine).toBe(endStart);
    expect(r.endAnchorLine).toBe(endStart);
    expect(r.endAnchorText).toBe(await Bench.readLineAt(fixture, endStart));
    expect(Number(r.endWindowBytes)).toBeLessThanOrEqual(128 * 1024);
    expect(Number(r.peakRssKb)).toBeLessThan(512 * 1024);

    // Edit one character in the middle line (caret is at the middle line's
    // column 0 after the middle jump; return to the middle first).
    await app.press("Middle");
    await app.waitFor("text:/^middle$/", { timeout: 60000 });
    r = await result();
    const originalMiddle = await Bench.readLineAt(fixture, middleLine);
    await app.press("Edit");
    await app.waitFor("text:/^edited$/", { timeout: 60000 });
    r = await result();
    expect(r.error).toBe(undefined);
    expect(r.editLine).toBe(middleLine);
    expect(r.editLineText).toBe(`x${originalMiddle}`);
    expect(r.editDirty).toBe(true);
    expect(Number(r.editRevision)).toBeGreaterThan(0);
    expect(Number(r.editMs)).toBeGreaterThan(0);
    expect(Number(r.editMaxJsStringBytes)).toBeLessThanOrEqual(128 * 1024);
    expect(Number(r.editJsBytesReturned)).toBeLessThanOrEqual(2 * 1024 * 1024);
    expect(Number(r.peakRssKb)).toBeLessThan(512 * 1024);

    // Undo / redo through the document keep the window's text consistent.
    await app.press("Undo");
    await app.waitFor("text:/^undone$/", { timeout: 60000 });
    r = await result();
    expect(r.error).toBe(undefined);
    expect(r.undoLine).toBe(middleLine);
    expect(r.undoLineText).toBe(originalMiddle);
    expect(r.undoDirty).toBe(true);
    await app.press("Redo");
    await app.waitFor("text:/^redone$/", { timeout: 60000 });
    r = await result();
    expect(r.error).toBe(undefined);
    expect(r.redoLine).toBe(middleLine);
    expect(r.redoLineText).toBe(`x${originalMiddle}`);

    // Keyboard undo/redo go to the document, not the Editor's own history.
    await app.keyboard.press("mod+z");
    await app.waitFor("text:/^undone$/", { timeout: 60000 });
    r = await result();
    expect(r.undoLineText).toBe(originalMiddle);
    await app.keyboard.press("mod+shift+z");
    await app.waitFor("text:/^redone$/", { timeout: 60000 });
    r = await result();
    expect(r.redoLineText).toBe(`x${originalMiddle}`);

    // Save streams the piece table to disk: the file changes by one byte.
    await app.press("Save");
    await app.waitFor("text:/^saved$/", { timeout: 120000 });
    r = await result();
    expect(r.error).toBe(undefined);
    expect(r.savedBytes).toBe(totalBytes + 1);
    expect(r.saveDirty).toBe(false);
    expect(Number(r.saveMs)).toBeGreaterThan(0);
    expect(Number(r.peakRssKb)).toBeLessThan(512 * 1024);
    expect(Number(r.saveMaxJsStringBytes)).toBeLessThanOrEqual(128 * 1024);
    expect(await Bench.fileSize(scenario.savePath)).toBe(totalBytes + 1);
    expect(await Bench.lineCountFile(scenario.savePath)).toBe(totalLines);
    expect(await Bench.readLineAt(scenario.savePath, middleLine)).toBe(`x${originalMiddle}`);
    expect(await Bench.readLineAt(scenario.savePath, 0)).toBe(firstLine);
    expect(await Bench.readLineAt(scenario.savePath, middleLine + 1)).toBe(
      await Bench.readLineAt(fixture, middleLine + 1),
    );

    // An edit at the window's bottom edge maps to the window's last line,
    // and undo restores it in the document.
    await app.press("Middle");
    await app.waitFor("text:/^middle$/", { timeout: 60000 });
    const edgeLine = middleStart + WINDOW_LINES - 1;
    const originalEdge = await Bench.readLineAt(fixture, edgeLine);
    await app.press("EdgeBottom");
    await app.waitFor("text:/^edge-end$/", { timeout: 60000 });
    r = await result();
    expect(r.error).toBe(undefined);
    expect(r.edgeKind).toBe("end");
    expect(r.edgeDocLine).toBe(edgeLine);
    expect(r.editLine).toBe(edgeLine);
    expect(r.editLineText).toBe(`x${originalEdge}`);
    await app.press("Undo");
    await app.waitFor("text:/^undone$/", { timeout: 60000 });
    r = await result();
    expect(r.undoLineText).toBe(originalEdge);
    expect(Number(r.peakRssKb)).toBeLessThan(512 * 1024);
    expect(Number(r.undoMaxJsStringBytes)).toBeLessThanOrEqual(128 * 1024);
  },
  300000,
);
