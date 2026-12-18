import { Text, View, type JSX } from "nsh";
import { cn } from "./cn";

export type BadgeVariant = "neutral" | "primary" | "success" | "warning" | "danger";
export type BadgeSize = "sm" | "md";

export interface BadgeProps {
  variant?: BadgeVariant;
  size?: BadgeSize;
  children?: JSX.Element;
  /** Convenience for a plain translated label. */
  label?: string;
  class?: string;
}

const variants: Record<BadgeVariant, string> = {
  neutral: "border-border bg-secondary text-muted-foreground",
  primary: "border-primary/30 bg-accent text-primary",
  success: "border-success/30 bg-success/10 text-success",
  warning: "border-warning/30 bg-warning/10 text-warning",
  danger: "border-destructive/30 bg-destructive/10 text-destructive",
};

const sizes: Record<BadgeSize, string> = {
  sm: "h-5 px-1.5",
  md: "h-6 px-2",
};

/** A compact status badge. Its content inherits the badge's semantic color. */
export function Badge(props: BadgeProps) {
  return (
    <View
      class={cn(
        "inline-flex flex-row items-center justify-center gap-1 rounded-(--radius-xs) border font-medium whitespace-nowrap",
        variants[props.variant ?? "neutral"],
        sizes[props.size ?? "sm"],
        props.class,
      )}
    >
      <If when={props.label}>{(label) => <Text class="text-sm font-medium">{label()}</Text>}</If>
      <If when={props.children}>{(content) => content()}</If>
    </View>
  );
}
