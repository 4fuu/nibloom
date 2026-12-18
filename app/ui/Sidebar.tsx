import { Scroll, View, type JSX } from "nsh";
import { cn } from "./cn";

export type SidebarWidth = "sm" | "md" | "lg";

export interface SidebarProps {
  /** Raw header content: the shell composes its 40-point top bar and 32-point context row here. */
  header?: JSX.Element;
  footer?: JSX.Element;
  width?: SidebarWidth;
  contentClass?: string;
  testID?: string;
  class?: string;
  children?: JSX.Element;
}

const widths: Record<SidebarWidth, string> = {
  sm: "w-60",
  md: "w-(--sidebar-default)",
  lg: "w-80",
};

/** The solid sidebar card. Its content scrolls on the card surface. */
export function Sidebar(props: SidebarProps) {
  return (
    <View
      testID={props.testID}
      class={cn(
        "flex-col overflow-hidden rounded-(--radius-panel) bg-card text-card-foreground",
        widths[props.width ?? "md"],
        props.class,
      )}
    >
      <If when={props.header}>{(header) => header()}</If>
      <Scroll class="flex-1" scrollbar={true} contentClass={cn("p-2", props.contentClass)}>
        <If when={props.children}>{(content) => content()}</If>
      </Scroll>
      <If when={props.footer}>
        {(footer) => (
          <View class="flex-row items-center gap-2 border-t border-border px-3 py-2">{footer()}</View>
        )}
      </If>
    </View>
  );
}
