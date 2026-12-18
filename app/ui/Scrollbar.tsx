import { Scrollbar as BaseScrollbar } from "nsh/base";
import type { Axis, ScrollbarMode, ScrollbarMotion, ScrollbarTheme } from "nsh/base";
import type { ViewRef } from "nsh";
import { cn } from "./cn";

export interface ScrollbarProps {
  scroll: ViewRef;
  axis?: Axis;
  mode?: ScrollbarMode;
  motion?: ScrollbarMotion;
  minThumbLength?: number;
  class?: string;
  thumbClass?: string;
  accessibilityLabel?: string;
}

/** A styled scrollbar wrapping nsh/base Scrollbar, placed on its target's edge. */
export function Scrollbar(props: ScrollbarProps) {
  return (
    <BaseScrollbar
      scroll={props.scroll}
      axis={props.axis}
      mode={props.mode}
      motion={props.motion}
      minThumbLength={props.minThumbLength}
      accessibilityLabel={props.accessibilityLabel}
      class={cn(
        "group",
        (props.axis ?? "vertical") === "vertical"
          ? "absolute inset-y-0 right-0 w-3 p-[3px]"
          : "absolute inset-x-0 bottom-0 h-3 p-[3px]",
        props.class,
      )}
      thumbClass={cn(
        "rounded-full bg-foreground/20 hover:bg-foreground/35 active:bg-foreground/50",
        props.axis === "horizontal" ? "h-full" : "w-full",
        props.thumbClass,
      )}
    />
  );
}

/** Apply the app's token scrollbar look to every scroll view that turns the platform bar off. */
export function installScrollbarTheme() {
  const look: ScrollbarTheme = {
    mode: "scrolling",
    motion: { idle: 900, enter: 120, exit: 180, entrance: "fade" },
    vertical: {
      class: "absolute inset-y-0 right-0 w-3 p-[3px] group",
      thumbClass: "w-full rounded-full bg-foreground/20 hover:bg-foreground/35 active:bg-foreground/50",
    },
    horizontal: {
      class: "absolute inset-x-0 bottom-0 h-3 p-[3px] group",
      thumbClass: "h-full rounded-full bg-foreground/20 hover:bg-foreground/35 active:bg-foreground/50",
    },
  };
  BaseScrollbar.setTheme(look);
}
