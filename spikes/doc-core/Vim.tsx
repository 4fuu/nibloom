import { computed, effect, keymap, mount, signal, Text, View } from "nsh";
import { Window } from "nsh/desktop";
import { Button, Editor, type EditorRef } from "nsh/base";
import { Doc, type DocState, type FoldState, type SelectionState } from "doc-core-native";

const INITIAL =
  "alpha beta gamma\none two three\nfoo bar baz\nline four\nline five\nline six\n";
const doc = new Doc(INITIAL);

function fmtSelection(selection: SelectionState): string {
  return `${selection.anchor.line}:${selection.anchor.column}-${selection.head.line}:${selection.head.column}`;
}

function fmtFolded(folded: FoldState[]): string {
  return folded.map((range) => `${range.start}-${range.end}`).join(",");
}

function keyToken(c: string): string {
  if (c === "=") return "plus";
  if (c === "-") return "minus";
  if (c === " ") return "space";
  return c;
}

const NORMAL_KEYS: [string, string][] = [];
for (const c of "abcdefghijklmnopqrstuvwxyz0123456789`-=[]\\;',./ ") {
  NORMAL_KEYS.push([keyToken(c), c]);
}
for (const c of "abcdefghijklmnopqrstuvwxyz") {
  NORMAL_KEYS.push([`shift+${c}`, c.toUpperCase()]);
}
const SHIFTED: [string, string][] = [
  ["`", "~"],
  ["1", "!"],
  ["2", "@"],
  ["3", "#"],
  ["4", "$"],
  ["5", "%"],
  ["6", "^"],
  ["7", "&"],
  ["8", "*"],
  ["9", "("],
  ["0", ")"],
  ["minus", "_"],
  ["plus", "+"],
  ["[", "{"],
  ["]", "}"],
  ["\\", "|"],
  [";", ":"],
  ["'", "\""],
  [",", "<"],
  [".", ">"],
  ["/", "?"],
];
for (const [base, shifted] of SHIFTED) {
  NORMAL_KEYS.push([`shift+${base}`, shifted]);
}
const NORMAL_NAMED: [string, string][] = [
  ["up", "<Up>"],
  ["down", "<Down>"],
  ["left", "<Left>"],
  ["right", "<Right>"],
  ["home", "<Home>"],
  ["end", "<End>"],
  ["pageup", "<PageUp>"],
  ["pagedown", "<PageDown>"],
];
NORMAL_KEYS.push(...NORMAL_NAMED);

// Keys Vim claims in every mode (including text editing keys inside a
// focused input, which need `when: "always"` and `overFocused`).
const ALWAYS_KEYS: [string, string][] = [
  ["escape", "<Esc>"],
  ["enter", "<CR>"],
  ["tab", "<Tab>"],
  ["backspace", "<BS>"],
  ["delete", "<Del>"],
  ["ctrl+r", "<C-r>"],
  ["ctrl+v", "<C-v>"],
];

export function VimApp() {
  const initial = doc.state();
  const text = signal(initial.text);
  const revision = signal(initial.revision);
  const dirty = signal(initial.dirty);
  const mode = signal(initial.mode);
  const pending = signal(initial.pending);
  const folded = signal(initial.folded);
  const selection = signal(fmtSelection(initial.selection));
  const message = signal(initial.message);
  const probe = signal("");

  let editor: EditorRef | undefined;

  function applyState(state: DocState, syncSelections: boolean) {
    text.set(state.text);
    revision.set(state.revision);
    dirty.set(state.dirty);
    mode.set(state.mode);
    pending.set(state.pending);
    folded.set(state.folded);
    selection.set(fmtSelection(state.selection));
    message.set(state.message);
    if (syncSelections) {
      editor?.setSelections(
        state.selections.map((item) => ({ anchor: item.anchor, head: item.head })),
      );
    }
  }

  function onVimKey(notation: string) {
    applyState(doc.vimKey(notation), true);
  }

  // Normal and visual mode keys: active only while not inserting. The
  // insert-mode text input keeps typing and input method composition.
  const inserting = computed(() => mode() === "insert");
  effect(() => {
    if (inserting()) return;
    const unbind = NORMAL_KEYS.map(([binding, notation]) =>
      keymap.bind(binding, () => onVimKey(notation), { when: "always", overFocused: true }),
    );
    return () => {
      for (const off of unbind) off();
    };
  });

  for (const [binding, notation] of ALWAYS_KEYS) {
    keymap.bind(binding, () => onVimKey(notation), { when: "always", overFocused: true });
  }

  function editorChanged(value: string) {
    if (mode() !== "insert") return;
    applyState(doc.syncTyping(value), false);
  }

  function fold() {
    applyState(doc.vimFold(3, 4), false);
  }

  function unfold() {
    applyState(doc.vimUnfold(), false);
  }

  function focus() {
    editor?.focus();
  }

  async function probeEditor() {
    const value = await editor?.value();
    probe.set(JSON.stringify(value ?? null));
  }

  return (
    <View class="flex-1 gap-2 bg-background p-2">
      <View class="flex-row flex-wrap items-center gap-2">
        <Button testID="btn-focus" onPress={focus} class="rounded-(--radius) border border-border bg-card px-2 py-1 text-sm text-foreground">
          <Text>Focus</Text>
        </Button>
        <Button testID="btn-fold" onPress={fold} class="rounded-(--radius) border border-border bg-card px-2 py-1 text-sm text-foreground">
          <Text>Fold 3-4</Text>
        </Button>
        <Button testID="btn-unfold" onPress={unfold} class="rounded-(--radius) border border-border bg-card px-2 py-1 text-sm text-foreground">
          <Text>Unfold</Text>
        </Button>
        <Button testID="btn-probe" onPress={probeEditor} class="rounded-(--radius) border border-border bg-card px-2 py-1 text-sm text-foreground">
          <Text>Probe</Text>
        </Button>
      </View>
      <Text testID="doc-text" class="text-xs text-muted-foreground">{JSON.stringify(text())}</Text>
      <Text testID="vim-meta" class="text-xs text-muted-foreground">
        {`mode=${mode()} rev=${revision()} dirty=${dirty()} sel=${selection()} pending=${pending()} folded=${fmtFolded(folded())} msg=${message()}`}
      </Text>
      <Text testID="probe" class="text-xs text-muted-foreground">{probe()}</Text>
      <View class="flex-1 overflow-hidden rounded-(--radius) border border-border">
        <Editor
          ref={(r) => (editor = r)}
          testID="vim-editor"
          value={text()}
          onChange={({ value }) => editorChanged(value)}
          readOnly={mode() !== "insert"}
          autoClose={false}
          autoIndent={false}
          foldRanges={folded().map((range) => ({ startLine: range.start, endLine: range.end }))}
          autoFocus
          class="flex-1"
        />
      </View>
    </View>
  );
}

mount(() => (
  <Window id="main">
    <VimApp />
  </Window>
));
