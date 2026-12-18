import type { JSX } from "nsh";
import { Popover as BasePopover } from "nsh/base";
import type { Align, Placement } from "nsh/base";
import { glassPopupClass, glassPopupStyle } from "./glassMaterial";
import { motion } from "./motion";
import { cn } from "./cn";

export interface PopoverProps {
  trigger: JSX.Element;
  children?: JSX.Element;
  open?: boolean | null;
  onOpenChange?: (event: { open: boolean }) => void;
  placement?: Placement;
  align?: Align;
  offset?: number;
  closeOnEscape?: boolean;
  closeOnPressOutside?: boolean;
  class?: string;
}

/** A glass popover anchored to its trigger, wrapping nsh/base Popover. */
export function Popover(props: PopoverProps) {
  return (
    <BasePopover
      trigger={props.trigger}
      open={props.open}
      onOpenChange={props.onOpenChange ? (event) => props.onOpenChange?.({ open: event.open }) : undefined}
      placement={props.placement}
      align={props.align}
      offset={props.offset ?? 6}
      closeOnEscape={props.closeOnEscape}
      closeOnPressOutside={props.closeOnPressOutside}
      popupClass={cn(glassPopupClass("floating"), "p-3", props.class)}
      popupStyle={glassPopupStyle()}
      popupStartingClass={motion.popupStarting}
      popupEndingClass={motion.popupEnding}
    >
      {props.children}
    </BasePopover>
  );
}
