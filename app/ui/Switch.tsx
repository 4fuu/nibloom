import { Text, View, type JSX } from "nsh";
import { Switch as BaseSwitch } from "nsh/base";
import { cn } from "./cn";
import { motion } from "./motion";

export interface SwitchProps {
  checked: boolean;
  onChange?: (event: { checked: boolean }) => void;
  disabled?: boolean;
  accessibilityLabel?: string;
  accessibilityHint?: string;
  label?: string;
  children?: JSX.Element;
  size?: "sm" | "md";
  class?: string;
}

/** An on/off switch wrapping nsh/base Switch, with styled track and thumb. */
export function Switch(props: SwitchProps) {
  return (
    <BaseSwitch
      checked={props.checked}
      onChange={props.onChange}
      disabled={props.disabled}
      accessibilityLabel={props.accessibilityLabel}
      accessibilityHint={props.accessibilityHint}
      class={cn("flex-row items-center gap-2 rounded-(--radius-xs) focus-visible:ring-2 focus-visible:ring-ring", props.class)}
      trackClass={cn(
        "h-5 w-9 rounded-(--radius-pill) bg-input p-0.5 hover:bg-input/80 active:bg-input/70",
        "checked:bg-primary checked:hover:bg-primary/90 checked:active:bg-primary/80",
        "disabled:opacity-50",
        motion.fast,
        props.size === "sm" ? "h-4 w-8" : "",
      )}
      thumbClass={cn(
        "size-4 rounded-full bg-background shadow-sm checked:translate-x-4",
        motion.fast,
        props.size === "sm" ? "size-3 checked:translate-x-4" : "",
      )}
    >
      <If when={props.label}>
        {(label) => <Text class="text-base text-foreground">{label()}</Text>}
      </If>
      <If when={props.children}>{(content) => content()}</If>
    </BaseSwitch>
  );
}
