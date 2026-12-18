import { mount, signal, Text, View } from "nsh";
import { Button } from "nsh/base";
import { Window } from "nsh/desktop";
import { TerminalPane } from "terminal-native";

type Route = "pty" | "winc";

function App() {
  const route = signal<Route>("pty");
  const title = signal("");
  const exitCode = signal<number | null>(null);
  const select = (next: Route) => {
    if (route() === next) return;
    title.set("");
    exitCode.set(null);
    route.set(next);
  };
  return (
    <View class="flex-1 flex-col bg-background p-4 gap-3">
      <View class="flex-row items-center justify-between gap-3">
        <View class="flex-col gap-1">
          <Text class="text-lg font-semibold text-foreground">Terminal spike</Text>
          <Text class="text-sm text-muted-foreground">
            {route() === "pty"
              ? "Route A: raw pseudo-terminal into NSH's emulator"
              : "Route B: winc-pty helper behind the NSH emulator adapter"}
          </Text>
        </View>
        <View class="flex-row gap-2">
          <Button
            testID="route-pty"
            class="px-3 py-1.5 rounded-md bg-secondary active:opacity-70"
            onPress={() => select("pty")}
          >
            <Text class="text-sm text-secondary-foreground">Route A</Text>
          </Button>
          <Button
            testID="route-winc"
            class="px-3 py-1.5 rounded-md bg-secondary active:opacity-70"
            onPress={() => select("winc")}
          >
            <Text class="text-sm text-secondary-foreground">Route B</Text>
          </Button>
        </View>
      </View>
      <View class="flex-row items-center gap-4">
        <Text class="text-sm text-muted-foreground">
          {title() ? `Title: ${title()}` : "Title: —"}
        </Text>
        <If when={exitCode() !== null}>
          <Text class="text-sm text-muted-foreground">{`Exited ${exitCode() ?? 0}`}</Text>
        </If>
      </View>
      {route() === "pty" ? (
        <TerminalPane
          testID="terminal-pane"
          mode="pty"
          onTitle={(e) => title.set(e.title)}
          onExit={(e) => exitCode.set(e.code)}
        />
      ) : (
        <TerminalPane
          testID="terminal-pane"
          mode="winc"
          onTitle={(e) => title.set(e.title)}
          onExit={(e) => exitCode.set(e.code)}
        />
      )}
    </View>
  );
}

mount(() => (
  <Window id="main">
    <App />
  </Window>
));
