import { Scroll, View, type JSX } from "nsh";
import { Glass } from "./GlassSurface";
import { cn } from "./cn";

export type SidebarWidth = "sm" | "md" | "lg";

export interface SidebarProps {
  header?: JSX.Element;
  footer?: JSX.Element;
  width?: SidebarWidth;
  testID?: string;
  class?: string;
  children?: JSX.Element;
}

const widths: Record<SidebarWidth, string> = {
  sm: "w-56",
  md: "w-64",
  lg: "w-72",
};

/** The floating glass sidebar. Its content scrolls beneath the glass surface. */
export function Sidebar(props: SidebarProps) {
  return (
    <Glass
      variant="surface"
      testID={props.testID}
      class={cn("flex-col overflow-hidden", widths[props.width ?? "md"], props.class)}
    >
      <If when={props.header}>
        {(header) => (
          <View class="flex-row items-center justify-between gap-2 border-b border-glass-edge px-3 py-2">
            {header()}
          </View>
        )}
      </If>
      <Scroll class="flex-1" scrollbar={true} contentClass="p-2">
        <If when={props.children}>{(content) => content()}</If>
      </Scroll>
      <If when={props.footer}>
        {(footer) => (
          <View class="flex-row items-center gap-2 border-t border-glass-edge px-3 py-2">
            {footer()}
          </View>
        )}
      </If>
    </Glass>
  );
}
