import { mount, signal, Text, View } from "nsh";
import { Window } from "nsh/desktop";
import { Button, Editor, type EditorRef, type EditorSelection } from "nsh/base";

const INITIAL = "alpha\nbeta\ngamma\n";

type Pane = "a" | "b";

/// The naive split pane: two controlled Editors sharing one TSX signal and
/// keeping their own histories (no Rust document).
export function NaiveApp() {
  const source = signal(INITIAL);
  const revision = signal(0);
  const active = signal<Pane>("a");
  const selA = signal("0:0-0:0");
  const selB = signal("0:0-0:0");
  const probe = signal("");

  let editorA: EditorRef | undefined;
  let editorB: EditorRef | undefined;
  const editorOf = (pane: Pane) => (pane === "a" ? editorA : editorB);

  function changed(value: string) {
    source.set(value);
    revision.update((r) => r + 1);
  }

  function selectionChanged(pane: Pane, selections: EditorSelection[]) {
    const primary = selections[selections.length - 1];
    if (!primary) return;
    const text = `${primary.anchor.line}:${primary.anchor.column}-${primary.head.line}:${primary.head.column}`;
    if (pane === "a") selA.set(text);
    else selB.set(text);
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
        <Button testID="btn-format" onPress={() => changed(source().toUpperCase())} class="rounded-(--radius) border border-border bg-card px-2 py-1 text-sm text-foreground">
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
      <Text testID="doc-text" class="text-xs text-muted-foreground">{JSON.stringify(source())}</Text>
      <Text testID="doc-meta" class="text-xs text-muted-foreground">{`rev=${revision()} dirty=${source() !== INITIAL} active=${active()}`}</Text>
      <Text testID="sel-a" class="text-xs text-muted-foreground">{`a=${selA()}`}</Text>
      <Text testID="sel-b" class="text-xs text-muted-foreground">{`b=${selB()}`}</Text>
      <Text testID="probe" class="text-xs text-muted-foreground">{probe()}</Text>
      <View class="flex-1 flex-row gap-2">
        <View class="flex-1 overflow-hidden rounded-(--radius) border border-border">
          <Editor
            ref={(r) => (editorA = r)}
            testID="pane-a"
            value={source()}
            onChange={({ value }) => changed(value)}
            onSelectionChange={({ selections }) => selectionChanged("a", selections)}
            onFocus={() => active.set("a")}
            class="flex-1"
          />
        </View>
        <View class="flex-1 overflow-hidden rounded-(--radius) border border-border">
          <Editor
            ref={(r) => (editorB = r)}
            testID="pane-b"
            value={source()}
            onChange={({ value }) => changed(value)}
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
    <NaiveApp />
  </Window>
));
