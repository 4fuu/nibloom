import type { JSX } from "nsh";
import { Progress as BaseProgress } from "nsh/base";
import { cn } from "./cn";
import { motion } from "./motion";

export interface ProgressProps {
  /** 0 to 100, clamped by the base component. */
  value?: number;
  indeterminate?: boolean;
  accessibilityLabel?: string;
  size?: "sm" | "md";
  children?: JSX.Element;
  class?: string;
}

/** A linear progress bar wrapping nsh/base Progress. */
export function Progress(props: ProgressProps) {
  return (
    <BaseProgress
      value={props.value}
      indeterminate={props.indeterminate}
      accessibilityLabel={props.accessibilityLabel}
      class={cn("gap-2", props.class)}
      trackClass={cn(
        "w-full overflow-hidden rounded-(--radius-pill) bg-muted",
        props.size === "sm" ? "h-1" : "h-1.5",
      )}
      indicatorClass={cn(
        "h-full rounded-(--radius-pill) bg-primary-fill",
        props.indeterminate ? `w-1/3 ${motion.pulse}` : motion.fast,
      )}
    >
      <If when={props.children}>{(content) => content()}</If>
    </BaseProgress>
  );
}
