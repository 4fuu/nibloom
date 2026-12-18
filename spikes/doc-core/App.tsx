import { keymap, mount, signal, Text, View } from "nsh";
import { Window } from "nsh/desktop";
import { Button, Editor, type EditorRef, type EditorSelection } from "nsh/base";
import { Doc, type DocState, type SelectionState } from "doc-core-native";

const INITIAL = "alpha\nbeta\ngamma\n";
const doc = new Doc(INITIAL);

type Pane = "a" | "b";

const EMPTY_SELECTION: SelectionState = {
  anchor: { line: 0, column: 0 },
  head: { line: 0, column: 0 },
};

export function App() {
  const initial = doc.state();
  const text = signal(initial.text);
  const revision = signal(initial.revision);
  const dirty = signal(initial.dirty);
  const active = signal<Pane>("a");
  const selA = signal<SelectionState>(EMPTY_SELECTION);
  const selB = signal<SelectionState>(EMPTY_SELECTION);
  const probe = signal("");
  const note = signal("");

  let editorA: EditorRef | undefined;
  let editorB: EditorRef | undefined;
  const editorOf = (pane: Pane) => (pane === "a" ? editorA : editorB);

  function applyState(state: DocState | null) {
    if (!state) return;
    text.set(state.text);
    revision.set(state.revision);
    dirty.set(state.dirty);
  }

  function syncFromEditor(pane: Pane, value: string) {
    active.set(pane);
    note.set("");
    applyState(doc.syncEditor(value));
  }

  function selectionChanged(pane: Pane, selections: EditorSelection[]) {
    const primary = selections[selections.length - 1];
    if (!primary) return;
    const selection: SelectionState = { anchor: primary.anchor, head: primary.head };
    if (pane === "a") selA.set(selection);
    else selB.set(selection);
    if (active() === pane) doc.setSelection(selection);
  }

  function undo() {
    note.set("");
    applyState(doc.undo());
  }

  function redo() {
    note.set("");
    applyState(doc.redo());
  }

  keymap.bind("mod+z", undo, { when: "always", overFocused: true });
  keymap.bind("mod+shift+z", redo, { when: "always", overFocused: true });
  keymap.bind("ctrl+y", redo, { when: "always", overFocused: true });

  function format() {
    try {
      note.set("");
      applyState(doc.replaceAll(revision(), text().toUpperCase()));
    } catch (error) {
      note.set(String(error));
    }
  }

  function focus(pane: Pane) {
    active.set(pane);
    editorOf(pane)?.focus();
  }

  function selectA() {
    editorA?.setSelections([{ anchor: { line: 2, column: 1 }, head: { line: 2, column: 4 } }]);
  }

  function selectB() {
    editorB?.setSelections([{ anchor: { line: 1, column: 2 }, head: { line: 2, column: 3 } }]);
  }

  function caretA() {
    editorA?.setSelections([{ anchor: { line: 0, column: 0 }, head: { line: 0, column: 0 } }]);
  }

  function caretB() {
    editorB?.setSelections([{ anchor: { line: 0, column: 0 }, head: { line: 0, column: 0 } }]);
  }

  async function probeEditors() {
    const a = await editorA?.value();
    const b = await editorB?.value();
    probe.set(JSON.stringify([a ?? null, b ?? null]));
  }

  return (
    <View class="flex-1 gap-2 bg-background p-2">
      <View class="flex-row flex-wrap items-center gap-2">
        <Button testID="btn-format" onPress={format} class="rounded-(--radius) border border-border bg-card px-2 py-1 text-sm text-foreground">
          <Text>Format</Text>
        </Button>
        <Button testID="btn-focus-a" onPress={() => focus("a")} class="rounded-(--radius) border border-border bg-card px-2 py-1 text-sm text-foreground">
          <Text>Focus A</Text>
        </Button>
        <Button testID="btn-focus-b" onPress={() => focus("b")} class="rounded-(--radius) border border-border bg-card px-2 py-1 text-sm text-foreground">
          <Text>Focus B</Text>
        </Button>
        <Button testID="btn-select-a" onPress={selectA} class="rounded-(--radius) border border-border bg-card px-2 py-1 text-sm text-foreground">
          <Text>Select A</Text>
        </Button>
        <Button testID="btn-select-b" onPress={selectB} class="rounded-(--radius) border border-border bg-card px-2 py-1 text-sm text-foreground">
          <Text>Select B</Text>
        </Button>
        <Button testID="btn-caret-a" onPress={caretA} class="rounded-(--radius) border border-border bg-card px-2 py-1 text-sm text-foreground">
          <Text>Caret A</Text>
        </Button>
        <Button testID="btn-caret-b" onPress={caretB} class="rounded-(--radius) border border-border bg-card px-2 py-1 text-sm text-foreground">
          <Text>Caret B</Text>
        </Button>
        <Button testID="btn-probe" onPress={probeEditors} class="rounded-(--radius) border border-border bg-card px-2 py-1 text-sm text-foreground">
          <Text>Probe</Text>
        </Button>
      </View>
      <Text testID="doc-text" class="text-xs text-muted-foreground">{JSON.stringify(text())}</Text>
      <Text testID="doc-meta" class="text-xs text-muted-foreground">{`rev=${revision()} dirty=${dirty()} active=${active()} note=${note()}`}</Text>
      <Text testID="sel-a" class="text-xs text-muted-foreground">{`a=${selA().anchor.line}:${selA().anchor.column}-${selA().head.line}:${selA().head.column}`}</Text>
      <Text testID="sel-b" class="text-xs text-muted-foreground">{`b=${selB().anchor.line}:${selB().anchor.column}-${selB().head.line}:${selB().head.column}`}</Text>
      <Text testID="probe" class="text-xs text-muted-foreground">{probe()}</Text>
      <View class="flex-1 flex-row gap-2">
        <View class="flex-1 overflow-hidden rounded-(--radius) border border-border">
          <Editor
            ref={(r) => (editorA = r)}
            testID="pane-a"
            value={text()}
            onChange={({ value }) => syncFromEditor("a", value)}
            onSelectionChange={({ selections }) => selectionChanged("a", selections)}
            onFocus={() => active.set("a")}
            class="flex-1"
          />
        </View>
        <View class="flex-1 overflow-hidden rounded-(--radius) border border-border">
          <Editor
            ref={(r) => (editorB = r)}
            testID="pane-b"
            value={text()}
            onChange={({ value }) => syncFromEditor("b", value)}
            onSelectionChange={({ selections }) => selectionChanged("b", selections)}
            onFocus={() => active.set("b")}
            class="flex-1"
          />
        </View>
      </View>
    </View>
  );
}

mount(() => (
  <Window id="main">
    <App />
  </Window>
));
