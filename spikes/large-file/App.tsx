// Windowed document demo: older files open without loading the whole text
// into JS. The Rust Document owns the file, history, revision and dirty
// state; the Editor shows 400 lines around the viewport and edits go back
// through Document.applyWindowText. The language toggle switches between
// NSH's built-in Rust highlighter and the Winc winc-syntax adapter.
import { host, keymap, mount, signal, Text, View } from "nsh";
import { Window } from "nsh/desktop";
import { Button, Editor } from "nsh/base";
import type { EditorRef, EditorSelection } from "nsh/base";
import { Bench, Document } from "large-file-native";
import type { WindowInfo } from "large-file-native";

type Params = {
  path?: string;
  language?: string;
};

const params: Params = host.params as Params;
const WINDOW_LINES = 400;
const SHIFT_LINES = 200;

const buttonClass =
  "flex-row items-center rounded-lg border border-border bg-card px-3 py-1.5 text-sm text-foreground hover:bg-muted active:opacity-80 selected:bg-accent selected:font-medium disabled:opacity-50";

function fileLabel(path: string): string {
  const at = Math.max(path.lastIndexOf("/"), path.lastIndexOf("\\"));
  return at >= 0 ? path.slice(at + 1) : path;
}

function App() {
  const resolvedPath = params.path ?? Bench.demoFile();
  let doc: Document | undefined;
  let openError = "";
  let initial: WindowInfo | null = null;
  try {
    doc = Document.open(resolvedPath);
    initial = doc.window(0, WINDOW_LINES);
  } catch (e) {
    openError = String(e);
  }

  const text = signal(initial?.text ?? "");
  const language = signal(params.language ?? "rust");
  const startLine = signal(initial?.startLine ?? 0);
  const lineCount = signal(initial?.lineCount ?? 0);
  const totalLines = signal(initial?.totalLines ?? 0);
  const totalBytes = signal(initial?.totalBytes ?? 0);
  const revision = signal(initial?.revision ?? 0);
  const dirty = signal(initial?.dirty ?? false);
  const caretLine = signal(0);
  const status = signal(openError ? `error: ${openError}` : "ready");

  let editor: EditorRef | undefined;
  let windowStart = initial?.startLine ?? 0;
  let windowStartByte = initial?.startByte ?? 0;
  let windowLineCount = initial?.lineCount ?? 0;
  let windowDocText = initial?.text ?? "";
  let baseRevision = initial?.revision ?? 0;
  let totalLineCount = initial?.totalLines ?? 0;
  let totalByteCount = initial?.totalBytes ?? 0;
  let windowDirty = initial?.dirty ?? false;
  let suppressSelection = false;
  let scrollBusy = false;
  let caretDocLine = 0;

  function syncDocSignals() {
    startLine.set(windowStart);
    lineCount.set(windowLineCount);
    totalLines.set(totalLineCount);
    totalBytes.set(totalByteCount);
    revision.set(baseRevision);
    dirty.set(windowDirty);
  }

  function applyWindow(w: WindowInfo) {
    windowStart = w.startLine;
    windowStartByte = w.startByte;
    windowLineCount = w.lineCount;
    windowDocText = w.text;
    baseRevision = w.revision;
    totalLineCount = w.totalLines;
    totalByteCount = w.totalBytes;
    windowDirty = w.dirty;
    suppressSelection = true;
    text.set(w.text);
    syncDocSignals();
  }

  function clearSuppressionSoon() {
    requestAnimationFrame(() => {
      requestAnimationFrame(() => {
        suppressSelection = false;
        scrollBusy = false;
      });
    });
  }

  function jumpTo(kind: "top" | "middle" | "end") {
    if (!doc) return;
    let target = 0;
    if (kind === "middle") target = Math.floor(totalLineCount / 2);
    if (kind === "end") target = Math.max(0, totalLineCount - 1);
    const start = Math.max(0, Math.min(target - Math.floor(WINDOW_LINES / 2), Math.max(0, totalLineCount - WINDOW_LINES)));
    if (kind === "top") {
      // Keep the first window as is when already at the top.
    }
    let w: WindowInfo;
    try {
      w = doc.window(start, WINDOW_LINES);
    } catch (e) {
      status.set(`jump failed: ${e}`);
      return;
    }
    const localLine = Math.max(0, Math.min(target - w.startLine, Math.max(0, w.lineCount - 1)));
    caretDocLine = w.startLine + localLine;
    caretLine.set(caretDocLine);
    scrollBusy = true;
    applyWindow(w);
    requestAnimationFrame(() => {
      editor?.scrollToLine(localLine);
      editor?.setSelections([
        { anchor: { line: localLine, column: 0 }, head: { line: localLine, column: 0 } },
      ]);
      clearSuppressionSoon();
      status.set(
        kind === "middle"
          ? "jumped to middle"
          : kind === "end"
            ? "jumped to end"
            : "jumped to top",
      );
    });
  }

  function shiftWindow(forward: boolean) {
    if (!doc) return;
    const oldStart = windowStart;
    const maxStart = Math.max(0, totalLineCount - WINDOW_LINES);
    const newStart = forward
      ? Math.min(maxStart, oldStart + SHIFT_LINES)
      : Math.max(0, oldStart - SHIFT_LINES);
    if (newStart === oldStart) return;
    let w: WindowInfo;
    try {
      w = doc.window(newStart, WINDOW_LINES);
    } catch (e) {
      status.set(`scroll failed: ${e}`);
      return;
    }
    const caretInWindow = caretDocLine >= w.startLine && caretDocLine < w.startLine + w.lineCount;
    const caretLocal = caretDocLine - w.startLine;
    scrollBusy = true;
    applyWindow(w);
    requestAnimationFrame(() => {
      editor?.scrollToLine(forward ? 0 : Math.max(0, w.lineCount - 1));
      if (caretInWindow) {
        editor?.setSelections([
          { anchor: { line: caretLocal, column: 0 }, head: { line: caretLocal, column: 0 } },
        ]);
      }
      clearSuppressionSoon();
      status.set(`window ${w.startLine + 1}–${w.startLine + w.lineCount}`);
    });
  }

  function onEditorChange(newValue: string) {
    if (!doc || newValue === windowDocText) return;
    try {
      const result = doc.applyWindowText(baseRevision, windowStartByte, windowDocText, newValue);
      baseRevision = result.revision;
      totalLineCount = result.totalLines;
      totalByteCount = result.totalBytes;
      windowDirty = result.dirty;
      windowDocText = newValue;
      text.set(newValue);
      syncDocSignals();
      status.set(`edited line ${result.line + 1}`);
    } catch (e) {
      status.set(`edit failed: ${e}`);
    }
  }

  function undo() {
    if (!doc) return;
    try {
      const result = doc.undo();
      if (result) {
        baseRevision = result.revision;
        totalLineCount = result.totalLines;
        totalByteCount = result.totalBytes;
        windowDirty = result.dirty;
        syncDocSignals();
        const w = doc.window(windowStart, WINDOW_LINES);
        applyWindow(w);
        status.set("undo");
        clearSuppressionSoon();
      }
    } catch (e) {
      status.set(`undo failed: ${e}`);
    }
  }

  function redo() {
    if (!doc) return;
    try {
      const result = doc.redo();
      if (result) {
        baseRevision = result.revision;
        totalLineCount = result.totalLines;
        totalByteCount = result.totalBytes;
        windowDirty = result.dirty;
        syncDocSignals();
        const w = doc.window(windowStart, WINDOW_LINES);
        applyWindow(w);
        status.set("redo");
        clearSuppressionSoon();
      }
    } catch (e) {
      status.set(`redo failed: ${e}`);
    }
  }

  function save() {
    if (!doc) return;
    try {
      const started = performance.now();
      const result = doc.saveTo(resolvedPath);
      baseRevision = doc.revision;
      totalByteCount = result.bytes;
      windowDirty = false;
      syncDocSignals();
      status.set(`saved ${result.bytes} bytes in ${Math.round(performance.now() - started)} ms`);
    } catch (e) {
      status.set(`save failed: ${e}`);
    }
  }

  function onEditorScroll(e: {
    offset: { x: number; y: number };
    contentSize: { width: number; height: number };
    size: { width: number; height: number };
  }) {
    if (!doc || scrollBusy || suppressSelection) return;
    const atBottom = e.offset.y + e.size.height >= e.contentSize.height - 4;
    const atTop = e.offset.y <= 4;
    if (atBottom && windowStart + windowLineCount < totalLineCount) {
      shiftWindow(true);
    } else if (atTop && windowStart > 0) {
      shiftWindow(false);
    }
  }

  function onSelectionChange(selections: EditorSelection[]) {
    if (suppressSelection || selections.length === 0) return;
    const primary = selections[selections.length - 1];
    caretDocLine = windowStart + primary.head.line;
    caretLine.set(caretDocLine);
  }

  keymap.bind("mod+z", undo, { overFocused: true, when: "always" });
  keymap.bind("mod+shift+z", redo, { overFocused: true, when: "always" });

  function bytesLabel(bytes: number): string {
    return bytes >= 1024 * 1024
      ? `${(bytes / (1024 * 1024)).toFixed(2)} MiB`
      : `${bytes} B`;
  }

  return (
    <View class="flex-1 flex-col bg-background">
      <View class="flex-row items-center justify-between gap-4 border-b border-border bg-card px-4 py-2.5">
        <View class="flex-col gap-0.5 min-w-0">
          <Text class="text-sm font-semibold text-foreground">{fileLabel(resolvedPath)}</Text>
          <Text class="text-xs text-muted-foreground">
            {`windowed document · ${totalLines().toLocaleString()} lines · ${bytesLabel(totalBytes())}`}
          </Text>
        </View>
        <View class="flex-row items-center gap-2">
          <Button class={buttonClass} disabled={!doc} onPress={() => jumpTo("top")}>
            <Text>Top</Text>
          </Button>
          <Button class={buttonClass} disabled={!doc} onPress={() => jumpTo("middle")}>
            <Text>Middle</Text>
          </Button>
          <Button class={buttonClass} disabled={!doc} onPress={() => jumpTo("end")}>
            <Text>End</Text>
          </Button>
          <View class="ml-1 flex-row items-center gap-1 border-l border-border pl-2">
            <Button
              class={buttonClass}
              selected={language() === "rust"}
              disabled={!doc}
              onPress={() => {
                language.set("rust");
                status.set("highlighting with rust");
              }}
            >
              <Text>NSH</Text>
            </Button>
            <Button
              class={buttonClass}
              selected={language() === "rust-winc"}
              disabled={!doc}
              onPress={() => {
                language.set("rust-winc");
                status.set("highlighting with rust-winc");
              }}
            >
              <Text>Winc</Text>
            </Button>
          </View>
          <Button class={buttonClass} disabled={!doc || !dirty()} onPress={save}>
            <Text>Save</Text>
          </Button>
        </View>
      </View>
      <View class="flex-1 min-h-0">
        <Editor
          testID="editor"
          ref={(r) => {
            editor = r;
          }}
          value={text()}
          language={language()}
          lineNumbers={true}
          onSelectionChange={({ selections }) => onSelectionChange(selections)}
          onChange={({ value }) => onEditorChange(value)}
          onScroll={(event) => onEditorScroll(event)}
          class="flex-1"
        />
      </View>
      <View class="flex-row items-center justify-between border-t border-border bg-card px-4 py-1.5">
        <Text class="text-xs text-muted-foreground">
          {`lines ${startLine() + 1}–${startLine() + lineCount()} of ${totalLines()} · ${status()}`}
        </Text>
        <Text class="text-xs text-muted-foreground">
          {`language=${language()} · rev ${revision()} · ${dirty() ? "modified" : "saved"} · caret ${caretLine() + 1}`}
        </Text>
      </View>
    </View>
  );
}

mount(() => (
  <Window id="main">
    <App />
  </Window>
));
