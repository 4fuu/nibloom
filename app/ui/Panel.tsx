import { View, type JSX } from "nsh";
import { cn } from "./cn";

export type PanelVariant = "card" | "solid" | "muted";
export type PanelPadding = "none" | "sm" | "md" | "lg";

export interface PanelProps {
  variant?: PanelVariant;
  padding?: PanelPadding;
  header?: JSX.Element;
  footer?: JSX.Element;
  class?: string;
  children?: JSX.Element;
}

const variants: Record<PanelVariant, string> = {
  card: "border border-border bg-card text-card-foreground",
  solid: "border border-border bg-background text-foreground",
  muted: "border border-border bg-muted text-foreground",
};

const paddings: Record<PanelPadding, string> = {
  none: "",
  sm: "p-2",
  md: "p-3",
  lg: "p-4",
};

/** A solid surface for settings, cards and dense reading (never glass). */
export function Panel(props: PanelProps) {
  return (
    <View class={cn("flex-col overflow-hidden rounded-(--radius-panel)", variants[props.variant ?? "card"], props.class)}>
      <If when={props.header}>
        {(header) => (
          <View class="flex-row items-center justify-between gap-2 border-b border-border px-3 py-2">
            {header()}
          </View>
        )}
      </If>
      <View class={cn("flex-col", paddings[props.padding ?? "md"])}>
        <If when={props.children}>{(content) => content()}</If>
      </View>
      <If when={props.footer}>
        {(footer) => (
          <View class="flex-row items-center gap-2 border-t border-border px-3 py-2">
            {footer()}
          </View>
        )}
      </If>
    </View>
  );
}
