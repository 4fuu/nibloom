import { Text, View } from "nsh";
import { cn } from "./cn";

export interface KbdProps {
  /** Key or shortcut label, e.g. a keymap label. */
  children: string;
  class?: string;
}

/** A keycap for a keyboard shortcut. */
export function Kbd(props: KbdProps) {
  return (
    <View
      class={cn(
        "inline-flex flex-row items-center justify-center rounded-(--radius-xs) border border-border bg-secondary px-1.5 py-0.5",
        props.class,
      )}
    >
      <Text class="font-mono text-sm text-muted-foreground">{props.children}</Text>
    </View>
  );
}
