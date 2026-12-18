import type { JSX } from "nsh";
import { Button as BaseButton } from "nsh/base";
import { Icon, type IconName } from "./Icon";
import { Tooltip } from "./Tooltip";
import { cn } from "./cn";
import { motion } from "./motion";

export type ButtonVariant = "primary" | "secondary" | "ghost" | "danger";
export type ButtonSize = "sm" | "md" | "lg";

export interface ButtonProps {
  variant?: ButtonVariant;
  size?: ButtonSize;
  disabled?: boolean;
  selected?: boolean;
  busy?: boolean;
  icon?: IconName;
  trailingIcon?: IconName;
  leading?: JSX.Element;
  trailing?: JSX.Element;
  accessibilityLabel?: string;
  accessibilityHint?: string;
  tooltip?: string;
  onPress?: () => void;
  testID?: string;
  class?: string;
  children?: JSX.Element;
}

const base = `inline-flex flex-row items-center justify-center rounded-(--radius-control) border font-medium whitespace-nowrap select-none focus-visible:ring-2 focus-visible:ring-ring disabled:opacity-50 ${motion.fast} ${motion.press}`;

const variants: Record<ButtonVariant, string> = {
  primary:
    "border-transparent bg-primary text-primary-foreground hover:bg-primary-hover active:bg-primary-active selected:bg-primary-active",
  secondary:
    "border-border bg-secondary text-secondary-foreground hover:bg-secondary-hover active:bg-secondary-active selected:bg-accent selected:text-accent-foreground",
  ghost:
    "border-transparent bg-transparent text-foreground hover:bg-glass-wash hover:text-foreground active:bg-glass-wash-strong selected:bg-glass-wash-selected selected:text-accent-foreground",
  danger:
    "border-transparent bg-destructive text-destructive-foreground hover:bg-destructive-hover active:bg-destructive-active selected:bg-destructive-active",
};

const sizes: Record<ButtonSize, string> = {
  sm: "h-7 gap-1.5 px-2.5 text-sm",
  md: "h-8 gap-2 px-3 text-base",
  lg: "h-9 gap-2 px-4 text-base",
};

export function Button(props: ButtonProps) {
  return (
    <BaseButton
      disabled={props.disabled}
      selected={props.selected}
      busy={props.busy}
      accessibilityLabel={props.accessibilityLabel}
      accessibilityHint={props.accessibilityHint}
      tooltip={props.tooltip ? <Tooltip label={props.tooltip} /> : undefined}
      onPress={props.onPress}
      testID={props.testID}
      class={cn(base, variants[props.variant ?? "primary"], sizes[props.size ?? "md"], props.class)}
    >
      <If when={props.busy}>
        <Icon name="loader" size={(props.size ?? "md") === "lg" ? 20 : 16} class={motion.pulse} />
      </If>
      <If when={props.busy ? null : props.icon}>
        {(name) => <Icon name={name()} size={(props.size ?? "md") === "lg" ? 20 : 16} />}
      </If>
      <If when={props.leading}>{(slot) => slot()}</If>
      <If when={props.children}>{(content) => content()}</If>
      <If when={props.trailingIcon}>
        {(name) => <Icon name={name()} size={(props.size ?? "md") === "lg" ? 20 : 16} />}
      </If>
      <If when={props.trailing}>{(slot) => slot()}</If>
    </BaseButton>
  );
}
