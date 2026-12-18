import { Text, type JSX } from "nsh";
import { Tooltip as BaseTooltip } from "nsh/base";
import type { Align, Placement } from "nsh/base";
import { glassClass, glassStyle } from "./glassMaterial";
import { motion } from "./motion";
import { cn } from "./cn";

export interface TooltipProps {
  /** Tooltip text; wrapped in a Text automatically. */
  label?: string;
  /** Custom content when the tooltip is more than text. */
  children?: JSX.Element;
  placement?: Placement;
  align?: Align;
  offset?: number;
  margin?: number;
  delay?: number;
  open?: boolean | null;
  defaultOpen?: boolean;
  disabled?: boolean;
  onOpenChange?: (event: { open: boolean }) => void;
  class?: string;
}

/** A glass tooltip bubble. Attach it to a trigger through the trigger's `tooltip` prop or wrap with base Tooltip. */
export function Tooltip(props: TooltipProps) {
  return (
    <BaseTooltip
      placement={props.placement}
      align={props.align}
      offset={props.offset}
      margin={props.margin}
      delay={props.delay}
      open={props.open}
      defaultOpen={props.defaultOpen}
      disabled={props.disabled}
      onOpenChange={props.onOpenChange ? (event) => props.onOpenChange?.({ open: event.open }) : undefined}
      class={cn(
        glassClass("overlay", "panel"),
        "max-w-64 px-2.5 py-1.5 text-xs text-popover-foreground",
        motion.panel,
        props.class,
      )}
      style={glassStyle("overlay")}
      startingClass={motion.popupStarting}
      endingClass={motion.popupEnding}
    >
      <If when={props.label}>
        {(label) => <Text class="text-xs text-popover-foreground">{label()}</Text>}
      </If>
      <If when={props.children}>{(content) => content()}</If>
    </BaseTooltip>
  );
}
