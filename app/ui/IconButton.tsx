import { Button as BaseButton } from "nsh/base";
import { Icon, type IconName } from "./Icon";
import { Tooltip } from "./Tooltip";
import { cn } from "./cn";
import { motion } from "./motion";

export type IconButtonVariant = "primary" | "secondary" | "ghost" | "danger";
export type IconButtonSize = "sm" | "md" | "lg";

export interface IconButtonProps {
  icon: IconName;
  /** Required: what screen readers announce for this icon-only control. */
  accessibilityLabel: string;
  /** Visible tooltip text; defaults to the accessibility label. */
  tooltip?: string;
  variant?: IconButtonVariant;
  size?: IconButtonSize;
  disabled?: boolean;
  selected?: boolean;
  busy?: boolean;
  onPress?: () => void;
  class?: string;
  desktop?: { windowDrag?: boolean; windowControl?: "minimize" | "maximize" | "close" };
  testID?: string;
}

const base = `inline-flex flex-row items-center justify-center rounded-(--radius-control) border focus-visible:ring-2 focus-visible:ring-ring disabled:opacity-50 ${motion.fast} ${motion.iconPress}`;

const variants: Record<IconButtonVariant, string> = {
  primary:
    "border-transparent bg-primary-fill text-primary-foreground hover:bg-primary-hover active:bg-primary-active selected:bg-primary-active",
  secondary:
    "border-border bg-secondary text-secondary-foreground hover:bg-secondary-hover active:bg-secondary-active selected:border-primary/40 selected:bg-accent selected:text-accent-foreground",
  ghost:
    "border-transparent bg-transparent text-foreground hover:bg-hover active:bg-active selected:bg-accent selected:text-accent-foreground",
  danger:
    "border-transparent bg-destructive text-destructive-foreground hover:bg-destructive-hover active:bg-destructive-active selected:bg-destructive-active",
};

const sizes: Record<IconButtonSize, string> = {
  sm: "size-(--button-small)",
  md: "size-(--button-height)",
  lg: "size-8",
};

export function IconButton(props: IconButtonProps) {
  return (
    <BaseButton
      disabled={props.disabled}
      selected={props.selected}
      busy={props.busy}
      accessibilityLabel={props.accessibilityLabel}
      tooltip={<Tooltip label={props.tooltip ?? props.accessibilityLabel} />}
      onPress={props.onPress}
      desktop={props.desktop}
      testID={props.testID}
      class={cn(base, variants[props.variant ?? "ghost"], sizes[props.size ?? "md"], props.class)}
    >
      <Icon name={props.icon} size={(props.size ?? "md") === "lg" ? 20 : 16} />
    </BaseButton>
  );
}
