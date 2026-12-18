import { Text } from "nsh";
import type { JSX } from "nsh";
import { Checkbox as BaseCheckbox } from "nsh/base";
import { Icon } from "./Icon";
import { cn } from "./cn";
import { motion } from "./motion";

export interface CheckboxProps {
  checked: boolean;
  indeterminate?: boolean;
  onChange?: (event: { checked: boolean }) => void;
  disabled?: boolean;
  invalid?: boolean;
  accessibilityLabel?: string;
  label?: string;
  children?: JSX.Element;
  class?: string;
}

/** A checkbox wrapping nsh/base Checkbox, with a styled box and mark. */
export function Checkbox(props: CheckboxProps) {
  return (
    <BaseCheckbox
      checked={props.checked}
      indeterminate={props.indeterminate}
      disabled={props.disabled}
      invalid={props.invalid}
      accessibilityLabel={props.accessibilityLabel}
      onChange={props.onChange}
      class={cn("flex-row items-center gap-2 rounded-(--radius-control) px-1 -mx-1  hover:bg-glass-wash active:bg-glass-wash-strong focus-visible:ring-2 focus-visible:ring-ring", props.disabled ? "opacity-50" : "", props.class)}
      indicatorClass={cn(
        "size-4 items-center justify-center rounded-(--radius-xs) border border-input bg-background text-transparent",
        "checked:border-primary checked:bg-primary checked:text-primary-foreground",
        "indeterminate:border-primary indeterminate:bg-primary indeterminate:text-primary-foreground",
        "disabled:opacity-50",
        motion.fast,
      )}
      indicator={<Icon name={props.indeterminate ? "minus" : "check"} size={16} />}
    >
      <If when={props.label}>
        {(label) => <Text class="text-base text-foreground">{label()}</Text>}
      </If>
      <If when={props.children}>{(content) => content()}</If>
    </BaseCheckbox>
  );
}
