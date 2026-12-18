// Windowed mode harness: Rust owns the document (text, history, revision,
// dirty state); the Editor shows a window of lines around the viewport and
// reports changes back. Only windows cross to JS.
import { host, keymap, mount, signal, Text, View } from "nsh";
import { Window } from "nsh/desktop";
import { Button, Editor } from "nsh/base";
import type { EditorRef, EditorSelection } from "nsh/base";
import { Bench, Document } from "large-file-native";
import type { WindowInfo } from "large-file-native";

type Params = {
  path?: string;
  savePath?: string;
  resultPath?: string;
  language?: string;
  windowLines?: number;
};

const params: Params = host.params as Params;
const WINDOW_LINES = Number(params.windowLines ?? 400);
const SHIFT_LINES = 200;

function firstLine(text: string): string {
  const at = text.indexOf("\n");
  return at < 0 ? text : text.slice(0, at);
}

function Windowed() {
  const status = signal("idle");
  const text = signal("");
  const showEditor = signal(false);
  const metrics = signal<Record<string, unknown>>({});
  const position = signal("line -");
  const docStatus = signal("lines 0 · bytes 0 · window 0..0 · rev 0 · clean");

  let doc: Document | undefined;
  let editor: EditorRef | undefined;
  let windowStart = 0;
  let windowStartByte = 0;
  let windowLineCount = 0;
  let windowDocText = "";
  let baseRevision = 0;
  let totalLines = 0;
  let totalBytes = 0;
  let dirty = false;
  let editStart = 0;
  let pendingOp: { doneStatus: string; label: string; extra?: () => Record<string, unknown> } | null = null;
  let suppressSelection = false;
  let scrollBusy = false;
  let caretDocLine = 0;

  function writeResult(next: Record<string, unknown>, nextStatus: string) {
    const merged = {
      ...metrics(),
      ...next,
      peakRssKb: Bench.peakRssKb(),
      rssKb: Bench.rssKb(),
    };
    metrics.set(merged);
    if (params.resultPath) {
      try {
        Bench.writeText(params.resultPath, JSON.stringify(merged));
      } catch {
        // Evidence is best effort.
      }
    }
    status.set(nextStatus);
  }

  function docStats(prefix: string): Record<string, unknown> {
    const out: Record<string, unknown> = {};
    if (!doc) return out;
    out[`${prefix}TotalLines`] = totalLines;
    out[`${prefix}TotalBytes`] = totalBytes;
    out[`${prefix}Revision`] = baseRevision;
    out[`${prefix}Dirty`] = dirty;
    out[`${prefix}MaxJsStringBytes`] = doc.maxJsStringBytes;
    out[`${prefix}JsBytesReturned`] = doc.jsBytesReturned;
    out[`${prefix}AddedBytes`] = doc.addedBytes;
    return out;
  }

  function refreshDocStatus() {
    docStatus.set(
      `lines ${totalLines} · bytes ${totalBytes} · window ${windowStart}..${windowStart + windowLineCount} · rev ${baseRevision} · ${dirty ? "dirty" : "clean"}`,
    );
  }

  function applyWindow(w: WindowInfo) {
    windowStart = w.startLine;
    windowStartByte = w.startByte;
    windowLineCount = w.lineCount;
    baseRevision = w.revision;
    totalLines = w.totalLines;
    totalBytes = w.totalBytes;
    dirty = w.dirty;
    windowDocText = w.text;
    text.set(w.text);
    showEditor.set(true);
    refreshDocStatus();
  }

  function open() {
    status.set("opening");
    try {
      Bench.evictCache(params.path ?? "");
    } catch {
      // Cold-open eviction is best effort.
    }
    const t0 = performance.now();
    try {
      doc = Document.open(params.path ?? "");
    } catch (e) {
      writeResult({ stage: "open", error: String(e), path: params.path }, "failed");
      return;
    }
    const docOpenMs = performance.now() - t0;
    const w0 = performance.now();
    let w: WindowInfo;
    try {
      w = doc.window(0, WINDOW_LINES);
    } catch (e) {
      writeResult({ stage: "window", error: String(e), docOpenMs }, "failed");
      return;
    }
    const windowReadMs = performance.now() - w0;
    suppressSelection = true;
    scrollBusy = true;
    applyWindow(w);
    const tSet = performance.now();
    requestAnimationFrame(() => {
      requestAnimationFrame(() => {
        suppressSelection = false;
        scrollBusy = false;
        const done = performance.now();
        writeResult(
          {
            path: params.path,
            windowLines: WINDOW_LINES,
            docOpenMs,
            windowReadMs,
            mountMs: performance.now() - tSet,
            openMs: done - t0,
            windowStartLine: w.startLine,
            windowLineCount: w.lineCount,
            windowBytes: w.text.length,
            anchorLine: w.startLine,
            anchorLineText: firstLine(w.text),
            ...docStats("open"),
          },
          "opened",
        );
      });
    });
  }

  function jumpTo(docLine: number, mode: "center" | "end", doneStatus: string, metricKey: string) {
    if (!doc) {
      writeResult({ stage: "jump", error: "document is not open" }, "failed");
      return;
    }
    const t0 = performance.now();
    const maxStart = Math.max(0, totalLines - WINDOW_LINES);
    const start =
      mode === "center"
        ? Math.min(maxStart, Math.max(0, docLine - Math.floor(WINDOW_LINES / 2)))
        : maxStart;
    let w: WindowInfo;
    try {
      w = doc.window(start, WINDOW_LINES);
    } catch (e) {
      writeResult({ stage: "jump", error: String(e) }, "failed");
      return;
    }
    const windowMs = performance.now() - t0;
    suppressSelection = true;
    scrollBusy = true;
    applyWindow(w);
    caretDocLine = docLine;
    const anchorLine = w.startLine;
    const anchorText = firstLine(w.text);
    const localLine = Math.min(
      Math.max(0, docLine - w.startLine),
      Math.max(0, w.lineCount - 1),
    );
    requestAnimationFrame(() => {
      const tScroll = performance.now();
      try {
        editor?.setSelections([
          {
            anchor: { line: localLine, column: 0 },
            head: { line: localLine, column: 0 },
          },
        ]);
        editor?.scrollToLine(localLine);
        editor?.focus();
      } finally {
        // Selection events from the replaced value arrive after this turn.
      }
      const scrollCallMs = performance.now() - tScroll;
      requestAnimationFrame(() => {
        suppressSelection = false;
        scrollBusy = false;
        const done = performance.now();
        const extra: Record<string, unknown> = {};
        extra[`${metricKey}Ms`] = done - t0;
        extra[`${metricKey}WindowMs`] = windowMs;
        extra[`${metricKey}ScrollCallMs`] = scrollCallMs;
        extra[`${metricKey}AnchorLine`] = anchorLine;
        extra[`${metricKey}AnchorText`] = anchorText;
        extra[`${metricKey}WindowBytes`] = w.text.length;
        extra[`${metricKey}StartLine`] = w.startLine;
        writeResult({ ...extra, ...docStats("jump") }, doneStatus);
      });
    });
  }

  function onEditorChange(newValue: string) {
    if (!doc) return;
    const old = windowDocText;
    if (newValue === old) return;
    const t0 = performance.now();
    try {
      const res = doc.applyWindowText(baseRevision, windowStartByte, old, newValue);
      baseRevision = res.revision;
      totalLines = res.totalLines;
      totalBytes = res.totalBytes;
      dirty = res.dirty;
      windowDocText = newValue;
      text.set(newValue);
      refreshDocStatus();
      const pending = pendingOp;
      pendingOp = null;
      if (!pending) return;
      const callbackMs = editStart ? performance.now() - editStart : null;
      const editLine = res.line;
      requestAnimationFrame(() => {
        let probeText = "";
        try {
          const probe = doc!.window(editLine, 1);
          probeText = firstLine(probe.text);
        } catch {
          probeText = "";
        }
        const done = performance.now();
        const extra: Record<string, unknown> = pending.extra ? pending.extra() : {};
        if (pending.doneStatus === "edited") {
          extra.mainEditCallbackMs = callbackMs;
          extra.mainEditMs = editStart ? done - editStart : null;
          extra.mainEditLine = editLine;
        }
        writeResult(
          {
            lastEditKind: pending.doneStatus,
            editLine,
            editLineText: probeText,
            editCallbackMs: callbackMs,
            editMs: editStart ? done - editStart : null,
            windowBytes: windowDocText.length,
            ...extra,
            ...docStats("edit"),
          },
          pending.doneStatus,
        );
        editStart = 0;
      });
    } catch (e) {
      writeResult({ stage: "edit", error: String(e) }, "failed");
    }
  }

  function startEdit(
    doneStatus: string,
    setup?: () => void,
    extra?: () => Record<string, unknown>,
  ) {
    if (!doc || !editor) {
      writeResult({ stage: "edit", error: "document or editor is not ready" }, "failed");
      return;
    }
    pendingOp = { doneStatus, label: doneStatus, extra };
    if (setup) {
      suppressSelection = true;
      try {
        setup();
      } finally {
        suppressSelection = false;
      }
    }
    editStart = performance.now();
    try {
      editor.insert("x");
    } catch (e) {
      pendingOp = null;
      writeResult({ stage: "edit", error: String(e) }, "failed");
    }
  }

  function editAtCaret() {
    startEdit("edited");
  }

  function editAtTopEdge() {
    const line = windowStart;
    startEdit(
      "edge-start",
      () => {
        editor?.setSelections([
          { anchor: { line: 0, column: 0 }, head: { line: 0, column: 0 } },
        ]);
      },
      () => ({ edgeKind: "start", edgeDocLine: line }),
    );
  }

  function editAtBottomEdge() {
    const localLast = Math.max(0, windowLineCount - 1);
    const docLine = windowStart + localLast;
    startEdit(
      "edge-end",
      () => {
        editor?.setSelections([
          { anchor: { line: localLast, column: 0 }, head: { line: localLast, column: 0 } },
        ]);
      },
      () => ({ edgeKind: "end", edgeDocLine: docLine }),
    );
  }

  function refreshAfterHistory(
    res: { line: number; revision: number; dirty: boolean; totalLines: number; totalBytes: number },
    doneStatus: string,
    kind: string,
    startedAt: number,
  ) {
    if (!doc) return;
    const maxStart = Math.max(0, res.totalLines - WINDOW_LINES);
    let start = windowStart;
    if (res.line < windowStart || res.line >= windowStart + windowLineCount) {
      start = Math.min(maxStart, Math.max(0, res.line - Math.floor(WINDOW_LINES / 2)));
    }
    start = Math.min(start, maxStart);
    let w: WindowInfo;
    try {
      w = doc.window(start, WINDOW_LINES);
    } catch (e) {
      writeResult({ stage: kind, error: String(e) }, "failed");
      return;
    }
    suppressSelection = true;
    scrollBusy = true;
    applyWindow(w);
    caretDocLine = res.line;
    const localLine = Math.min(
      Math.max(0, res.line - w.startLine),
      Math.max(0, w.lineCount - 1),
    );
    requestAnimationFrame(() => {
      try {
        editor?.setSelections([
          { anchor: { line: localLine, column: 0 }, head: { line: localLine, column: 0 } },
        ]);
        editor?.scrollToLine(localLine);
        editor?.focus();
      } finally {
        // Selection events from the replaced value arrive after this turn.
      }
      requestAnimationFrame(() => {
        suppressSelection = false;
        scrollBusy = false;
        let probeText = "";
        try {
          probeText = firstLine(doc!.window(res.line, 1).text);
        } catch {
          probeText = "";
        }
        const done = performance.now();
        const extra: Record<string, unknown> = {};
        extra[`${kind}Line`] = res.line;
        extra[`${kind}LineText`] = probeText;
        extra[`${kind}Ms`] = done - startedAt;
        extra[`${kind}WindowStartLine`] = w.startLine;
        writeResult({ ...extra, ...docStats(kind) }, doneStatus);
      });
    });
  }

  function undo() {
    if (!doc) {
      writeResult({ stage: "undo", error: "document is not open" }, "failed");
      return;
    }
    const t0 = performance.now();
    status.set("undoing");
    try {
      const res = doc.undo();
      if (!res) {
        writeResult({ undoAvailable: false }, "nothing-undone");
        return;
      }
      refreshAfterHistory(res, "undone", "undo", t0);
    } catch (e) {
      writeResult({ stage: "undo", error: String(e) }, "failed");
    }
  }

  function redo() {
    if (!doc) {
      writeResult({ stage: "redo", error: "document is not open" }, "failed");
      return;
    }
    const t0 = performance.now();
    status.set("redoing");
    try {
      const res = doc.redo();
      if (!res) {
        writeResult({ redoAvailable: false }, "nothing-redone");
        return;
      }
      refreshAfterHistory(res, "redone", "redo", t0);
    } catch (e) {
      writeResult({ stage: "redo", error: String(e) }, "failed");
    }
  }

  function save() {
    if (!doc) {
      writeResult({ stage: "save", error: "document is not open" }, "failed");
      return;
    }
    status.set("saving");
    const t0 = performance.now();
    try {
      const res = doc.saveTo(params.savePath ?? "");
      const done = performance.now();
      dirty = doc.dirty;
      refreshDocStatus();
      writeResult(
        {
          saveMs: done - t0,
          saveWriteMs: res.rustWriteMs,
          savedBytes: res.bytes,
          ...docStats("save"),
        },
        "saved",
      );
    } catch (e) {
      writeResult({ stage: "save", error: String(e) }, "failed");
    }
  }

  function shiftWindow(forward: boolean, offsetY: number) {
    if (!doc) return;
    const oldStart = windowStart;
    const maxStart = Math.max(0, totalLines - WINDOW_LINES);
    const newStart = forward
      ? Math.min(maxStart, oldStart + SHIFT_LINES)
      : Math.max(0, oldStart - SHIFT_LINES);
    if (newStart === oldStart) return;
    const localTop = Math.min(
      Math.max(0, windowLineCount - 1),
      Math.max(0, Math.floor(offsetY / 20)),
    );
    const docTop = oldStart + localTop;
    const t0 = performance.now();
    let w: WindowInfo;
    try {
      w = doc.window(newStart, WINDOW_LINES);
    } catch (e) {
      writeResult({ stage: "scroll", error: String(e) }, "failed");
      return;
    }
    const newLocalTop = Math.min(
      Math.max(0, docTop - w.startLine),
      Math.max(0, w.lineCount - 1),
    );
    const caretInWindow =
      caretDocLine >= w.startLine && caretDocLine < w.startLine + w.lineCount;
    const caretLocal = caretDocLine - w.startLine;
    suppressSelection = true;
    scrollBusy = true;
    applyWindow(w);
    requestAnimationFrame(() => {
      try {
        editor?.scrollToLine(newLocalTop);
        if (caretInWindow) {
          editor?.setSelections([
            { anchor: { line: caretLocal, column: 0 }, head: { line: caretLocal, column: 0 } },
          ]);
        }
      } finally {
        // Selection events from the replaced value arrive after this turn.
      }
      requestAnimationFrame(() => {
        suppressSelection = false;
        scrollBusy = false;
        writeResult(
          {
            scrollOldStart: oldStart,
            scrollNewStart: w.startLine,
            scrollDelta: w.startLine - oldStart,
            scrollAnchorLine: w.startLine,
            scrollAnchorText: firstLine(w.text),
            scrollCaretDocLine: caretInWindow ? caretDocLine : null,
            scrollLocalTop: newLocalTop,
            scrollMs: performance.now() - t0,
            scrollWindowBytes: w.text.length,
            ...docStats("scroll"),
          },
          "scrolled",
        );
      });
    });
  }

  function scrollToEdge() {
    if (!doc || !editor) {
      writeResult({ stage: "scroll", error: "document or editor is not ready" }, "failed");
      return;
    }
    status.set("scrolling");
    // Scroll down to the bottom of the current window; onScroll notices the
    // viewport reached its edge and shifts the window to the next lines.
    editor.setScrollOffset({ x: 0, y: 100000 });
  }

  function onEditorScroll(e: {
    offset: { x: number; y: number };
    contentSize: { width: number; height: number };
    size: { width: number; height: number };
  }) {
    if (!doc || scrollBusy || suppressSelection) return;
    const atBottom = e.offset.y + e.size.height >= e.contentSize.height - 4;
    const atTop = e.offset.y <= 4;
    if (atBottom && windowStart + windowLineCount < totalLines) {
      shiftWindow(true, e.offset.y);
    } else if (atTop && windowStart > 0) {
      shiftWindow(false, e.offset.y);
    }
  }

  function onSelectionChange(selections: EditorSelection[]) {
    if (suppressSelection || !doc || selections.length === 0) return;
    const primary = selections[selections.length - 1];
    const localLine = primary.head.line;
    const docLine = windowStart + localLine;
    caretDocLine = docLine;
    position.set(`${docLine + 1} : ${primary.head.column + 1}`);
  }

  keymap.bind("mod+z", () => undo(), { overFocused: true, when: "always" });
  keymap.bind("mod+shift+z", () => redo(), { overFocused: true, when: "always" });

  return (
    <View class="flex-1 bg-background">
      <View class="flex-row flex-wrap items-center gap-2 border-b border-border p-2">
        <Button onPress={open}>
          <Text>Open</Text>
        </Button>
        <Button onPress={editAtCaret}>
          <Text>Edit</Text>
        </Button>
        <Button onPress={editAtTopEdge}>
          <Text>EdgeTop</Text>
        </Button>
        <Button onPress={editAtBottomEdge}>
          <Text>EdgeBottom</Text>
        </Button>
        <Button onPress={() => doc && jumpTo(Math.floor(totalLines / 2), "center", "middle", "middle")}>
          <Text>Middle</Text>
        </Button>
        <Button onPress={() => doc && jumpTo(Math.max(0, totalLines - 1), "end", "end", "end")}>
          <Text>End</Text>
        </Button>
        <Button onPress={scrollToEdge}>
          <Text>Scroll</Text>
        </Button>
        <Button onPress={undo}>
          <Text>Undo</Text>
        </Button>
        <Button onPress={redo}>
          <Text>Redo</Text>
        </Button>
        <Button onPress={save}>
          <Text>Save</Text>
        </Button>
      </View>
      <View class="flex-row items-center gap-3 px-3 py-1">
        <Text class="text-xs text-muted-foreground">{status()}</Text>
        <Text class="text-xs text-muted-foreground">{position()}</Text>
        <Text class="text-xs text-muted-foreground">{docStatus()}</Text>
      </View>
      <View class="flex-1">
        <If when={showEditor()}>
          <Editor
            testID="editor"
            ref={(r) => {
              editor = r;
            }}
            value={text()}
            language={params.language ?? "rust"}
            lineNumbers={true}
            onSelectionChange={({ selections }) => onSelectionChange(selections)}
            onChange={({ value }) => onEditorChange(value)}
            onScroll={(event) => onEditorScroll(event)}
            class="flex-1"
          />
        </If>
      </View>
    </View>
  );
}

mount(() => (
  <Window id="main">
    <Windowed />
  </Window>
));
