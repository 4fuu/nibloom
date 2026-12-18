import { View, type JSX } from "nsh";
import { cn } from "./cn";

export interface StatusBarProps {
  left?: JSX.Element;
  right?: JSX.Element;
  children?: JSX.Element;
  testID?: string;
  class?: string;
}

/** The solid status bar across the window's bottom edge, below the cards. */
export function StatusBar(props: StatusBarProps) {
  return (
    <View
      testID={props.testID}
      class={cn(
        "h-(--status-height) shrink-0 flex-row items-center justify-between gap-3 bg-background px-3.5 text-sm text-muted-foreground",
        props.class,
      )}
    >
      <View class="flex-row items-center gap-1.5">
        <If when={props.left}>{(slot) => slot()}</If>
        <If when={props.children}>{(slot) => slot()}</If>
      </View>
      <View class="flex-row items-center gap-3.5">
        <If when={props.right}>{(slot) => slot()}</If>
      </View>
    </View>
  );
}
