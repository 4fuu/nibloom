import { View, type JSX } from "nsh";
import { Glass } from "./GlassSurface";
import { cn } from "./cn";

export interface StatusBarProps {
  left?: JSX.Element;
  right?: JSX.Element;
  children?: JSX.Element;
  testID?: string;
  class?: string;
}

/** The floating glass status bar at the bottom edge of the editor. */
export function StatusBar(props: StatusBarProps) {
  return (
    <Glass
      variant="surface"
      testID={props.testID}
      class={cn("h-7 flex-row items-center justify-between gap-3 px-3 text-xs text-muted-foreground", props.class)}
    >
      <View class="flex-row items-center gap-2">
        <If when={props.left}>{(slot) => slot()}</If>
        <If when={props.children}>{(slot) => slot()}</If>
      </View>
      <View class="flex-row items-center gap-2">
        <If when={props.right}>{(slot) => slot()}</If>
      </View>
    </Glass>
  );
}
