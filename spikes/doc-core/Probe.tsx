import { mount, signal, Text, View } from "nsh";
import { Window } from "nsh/desktop";
import { Button, Editor, type EditorRef } from "nsh/base";

const INITIAL = "one\ntwo\n";

/// Probes `EditorRef.setValue` and `EditorRef.edit`: both are undoable steps
/// of the Editor's own history and have no option to skip recording.
export function ProbeApp() {
  let editor: EditorRef | undefined;
  const value = signal(INITIAL);
  const canUndo = signal("");
  const canRedo = signal("");

  async function readUndo() {
    canUndo.set(String(await editor?.canUndo()));
    canRedo.set(String(await editor?.canRedo()));
  }

  async function readValue() {
    value.set((await editor?.value()) ?? "");
    await readUndo();
  }

  function setValue() {
    editor?.setValue("ONE\nTWO\n");
    value.set("ONE\nTWO\n");
  }

  function editFirstWord() {
    editor?.edit([
      {
        range: { start: { line: 0, column: 0 }, end: { line: 0, column: 3 } },
        text: "ONE",
      },
    ]);
    value.set("ONE\ntwo\n");
  }

  function runUndo() {
    editor?.run("undo");
  }

  return (
    <View class="flex-1 gap-2 bg-background p-2">
      <View class="flex-row flex-wrap items-center gap-2">
        <Button testID="btn-set-value" onPress={setValue} class="rounded-(--radius) border border-border bg-card px-2 py-1 text-sm text-foreground">
          <Text>SetValue</Text>
        </Button>
        <Button testID="btn-edit" onPress={editFirstWord} class="rounded-(--radius) border border-border bg-card px-2 py-1 text-sm text-foreground">
          <Text>Edit</Text>
        </Button>
        <Button testID="btn-undo" onPress={runUndo} class="rounded-(--radius) border border-border bg-card px-2 py-1 text-sm text-foreground">
          <Text>Run Undo</Text>
        </Button>
        <Button testID="btn-read" onPress={readValue} class="rounded-(--radius) border border-border bg-card px-2 py-1 text-sm text-foreground">
          <Text>Read</Text>
        </Button>
      </View>
      <Text testID="probe-value" class="text-xs text-muted-foreground">{JSON.stringify(value())}</Text>
      <Text testID="probe-undo" class="text-xs text-muted-foreground">{`canUndo=${canUndo()} canRedo=${canRedo()}`}</Text>
      <View class="flex-1 overflow-hidden rounded-(--radius) border border-border">
        <Editor
          ref={(r) => (editor = r)}
          testID="probe-editor"
          defaultValue={INITIAL}
          onChange={({ value: next }) => value.set(next)}
          class="flex-1"
        />
      </View>
    </View>
  );
}

mount(() => (
  <Window id="main">
    <ProbeApp />
  </Window>
));
