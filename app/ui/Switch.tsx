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
  const small = () => props.size === "sm";
  return (
    <BaseSwitch
      checked={props.checked}
      onChange={props.onChange}
      disabled={props.disabled}
      accessibilityLabel={props.accessibilityLabel}
      accessibilityHint={props.accessibilityHint}
      class={cn("flex-row items-center gap-2 rounded-(--radius-control) focus-visible:ring-2 focus-visible:ring-ring", props.class)}
      trackClass={cn(
        "h-(--switch-height) w-(--switch-width) rounded-(--radius-pill) bg-foreground/15 p-0.5 hover:bg-foreground/20 active:bg-foreground/25",
        "checked:bg-primary-fill checked:hover:bg-primary-hover checked:active:bg-primary-active",
        "disabled:opacity-50",
        motion.fast,
        small() ? "h-4 w-7" : "",
      )}
      thumbClass={cn(
        "size-3.5 rounded-(--radius-pill) bg-primary-foreground checked:translate-x-3.5",
        motion.fast,
        small() ? "size-3 checked:translate-x-3" : "",
      )}
    >
      <If when={props.label}>
        {(label) => <Text class="text-base text-foreground">{label()}</Text>}
      </If>
      <If when={props.children}>{(content) => content()}</If>
    </BaseSwitch>
  );
}
