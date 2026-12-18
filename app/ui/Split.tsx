import type { JSX } from "nsh";
import { ResizablePanel, ResizablePanelGroup } from "nsh/base";
import type { Axis } from "nsh/base";
import { cn } from "./cn";
import { t } from "nsh/i18n";

const defaultHandleClass =
  "bg-border transition-colors duration-[120ms] ease-out group-hover:bg-primary/60 group-active:bg-primary group-focus-visible:bg-primary";
const defaultThumbClass =
  "h-5 w-[3px] rounded-full bg-muted-foreground opacity-0 group-hover:opacity-40 group-active:opacity-70 transition-opacity duration-[120ms] ease-out motion-reduce:transition-none";

export interface SplitProps {
  axis?: Axis;
  onResize?: (event: { sizes: number[] }) => void;
  handleClass?: string;
  handleThumbClass?: string | null;
  handleAccessibilityLabel?: string;
  class?: string;
  children?: JSX.Element;
}

/** Resizable panes wrapping nsh/base ResizablePanelGroup, with a hairline handle. */
export function Split(props: SplitProps) {
  return (
    <ResizablePanelGroup
      axis={props.axis}
      onResize={props.onResize}
      class={cn("flex-1", props.class)}
      handleClass={props.handleClass ?? defaultHandleClass}
      handleThumbClass={props.handleThumbClass === undefined ? defaultThumbClass : props.handleThumbClass}
      handleAccessibilityLabel={props.handleAccessibilityLabel ?? t("ui.split.resize")}
    >
      {props.children}
    </ResizablePanelGroup>
  );
}

export interface SplitPaneProps {
  size?: number | null;
  minSize?: number;
  maxSize?: number | null;
  fixed?: boolean;
  visible?: boolean;
  onResize?: (event: { size: number }) => void;
  class?: string;
  children?: JSX.Element;
}

export function SplitPane(props: SplitPaneProps) {
  return (
    <ResizablePanel
      size={props.size}
      minSize={props.minSize}
      maxSize={props.maxSize}
      fixed={props.fixed}
      visible={props.visible}
      onResize={props.onResize}
      class={cn("overflow-hidden", props.class)}
    >
      {props.children}
    </ResizablePanel>
  );
}
