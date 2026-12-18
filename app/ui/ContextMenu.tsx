import type { JSX } from "nsh";
import { ContextMenu as BaseContextMenu } from "nsh/base";
import { glassPopupClass, glassPopupStyle } from "./glassMaterial";
import { motion } from "./motion";
import { cn } from "./cn";

export interface ContextMenuProps {
  trigger: JSX.Element;
  children?: JSX.Element;
  open?: boolean | null;
  onOpenChange?: (event: { open: boolean }) => void;
  disabled?: boolean;
  closeOnPressOutside?: boolean;
  class?: string;
}

export function ContextMenu(props: ContextMenuProps) {
  return (
    <BaseContextMenu
      trigger={props.trigger}
      open={props.open}
      onOpenChange={props.onOpenChange ? (event) => props.onOpenChange?.({ open: event.open }) : undefined}
      disabled={props.disabled}
      closeOnPressOutside={props.closeOnPressOutside}
      popupClass={cn(glassPopupClass("popup"), "min-w-40", props.class)}
      popupStyle={glassPopupStyle()}
      popupStartingClass={motion.popupStarting}
      popupEndingClass={motion.popupEnding}
      backdropClass="bg-transparent"
    >
      {props.children}
    </BaseContextMenu>
  );
}
