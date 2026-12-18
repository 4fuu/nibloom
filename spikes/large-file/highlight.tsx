// Side-by-side comparison: the same Rust text in two NSH Editors, one
// highlighted by NSH's built-in syntect pipeline (language="rust") and one
// by Winc's winc-syntax through the app's EditorHighlighter
// (language="rust-winc").
import { host, mount, signal, Text, View } from "nsh";
import { Window } from "nsh/desktop";
import { Editor } from "nsh/base";
import { Bench } from "large-file-native";

type Params = {
  path?: string;
};

const params: Params = host.params as Params;

function HighlightPage() {
  const samplePath = params.path;
  const text = signal(samplePath ? Bench.readSmallFile(samplePath) : Bench.highlightSample());
  const status = signal("highlighting…");

  requestAnimationFrame(() => {
    requestAnimationFrame(() => {
      status.set(
        `highlighter ready · ${text().length} bytes · same text, two highlighters`,
      );
    });
  });

  return (
    <View class="flex-1 flex-col bg-background">
      <View class="flex-row items-center justify-between border-b border-border bg-card px-4 py-2.5">
        <Text class="text-sm font-medium text-foreground">
          Rust highlighting · same text, two engines
        </Text>
        <Text class="text-xs text-muted-foreground">
          NSH built-in (language="rust") vs Winc winc-syntax (language="rust-winc")
        </Text>
      </View>
      <View class="flex-1 flex-row min-h-0">
        <View class="flex-1 flex-col min-w-0 border-r border-border">
          <View class="border-b border-border bg-card px-4 py-1.5">
            <Text class="text-xs font-medium text-muted-foreground">
              NSH built-in · syntect · 55 languages · language="rust"
            </Text>
          </View>
          <Editor class="flex-1" value={text()} language="rust" readOnly={true} />
        </View>
        <View class="flex-1 flex-col min-w-0">
          <View class="border-b border-border bg-card px-4 py-1.5">
            <Text class="text-xs font-medium text-muted-foreground">
              Winc · winc-syntax · 127 languages · language="rust-winc"
            </Text>
          </View>
          <Editor class="flex-1" value={text()} language="rust-winc" readOnly={true} />
        </View>
      </View>
      <View class="border-t border-border bg-card px-4 py-1.5">
        <Text class="text-xs text-muted-foreground">{status()}</Text>
      </View>
    </View>
  );
}

mount(() => (
  <Window id="main">
    <HighlightPage />
  </Window>
));
