import { signal, Text, View } from "nsh";
import { Select as BaseSelect } from "nsh/base";
import type { Align, Placement, SelectItem } from "nsh/base";
import { glassPopupClass, glassPopupStyle } from "./glassMaterial";
import { motion } from "./motion";
import { Icon } from "./Icon";
import { cn } from "./cn";

export type { SelectItem };
export type SelectSize = "sm" | "md" | "lg";

export interface SelectProps {
  items: SelectItem[];
  value?: string | null;
  defaultValue?: string | null;
  onChange?: (event: { value: string | null }) => void;
  placeholder?: string;
  disabled?: boolean;
  size?: SelectSize;
  searchable?: boolean;
  searchPlaceholder?: string;
  searchAccessibilityLabel?: string;
  open?: boolean | null;
  onOpenChange?: (event: { open: boolean }) => void;
  placement?: Placement;
  align?: Align;
  accessibilityLabel?: string;
  testID?: string;
  class?: string;
}

const heights: Record<SelectSize, string> = {
  sm: "h-(--button-small) px-2 text-sm",
  md: "h-(--button-height) px-2.5 text-base",
  lg: "h-8 px-3 text-base",
};

/** A styled Select wrapping nsh/base Select, with a glass popup and all parts styled. */
export function Select(props: SelectProps) {
  const local = signal<string | null>(props.defaultValue ?? null);
  const current = () => (props.value !== undefined ? props.value : local());
  const title = () => {
    const found = props.items.find((item) => item.value === current());
    return found?.title ?? props.placeholder ?? "";
  };
  const change = (event: { value: string | null }) => {
    if (props.value === undefined) local.set(event.value);
    props.onChange?.(event);
  };
  return (
    <BaseSelect
      items={props.items}
      value={props.value}
      defaultValue={props.defaultValue}
      onChange={change}
      placeholder={props.placeholder}
      disabled={props.disabled}
      searchable={props.searchable}
      searchPlaceholder={props.searchPlaceholder}
      searchAccessibilityLabel={props.searchAccessibilityLabel}
      open={props.open}
      onOpenChange={props.onOpenChange ? (event) => props.onOpenChange?.({ open: event.open }) : undefined}
      placement={props.placement}
      align={props.align}
      accessibilityLabel={props.accessibilityLabel}
      testID={props.testID}
      trigger={
        <View
          class={cn(
            "flex-row items-center justify-between gap-2 rounded-(--radius-control) bg-muted text-foreground hover:bg-secondary-hover active:bg-secondary-active focus-visible:ring-2 focus-visible:ring-ring",
            props.disabled ? "opacity-50" : "",
            motion.fast,
            heights[props.size ?? "md"],
            props.class,
          )}
        >
          <Text class={cn("flex-1", current() === null ? "text-muted-foreground" : "text-foreground")}>
            {title()}
          </Text>
          <Icon name="chevron-down" size={(props.size ?? "md") === "lg" ? 20 : 16} class="text-muted-foreground" />
        </View>
      }
      popupClass={glassPopupClass("popup")}
      popupStyle={glassPopupStyle()}
      popupStartingClass={motion.popupStarting}
      popupEndingClass={motion.popupEnding}
      backdropClass="bg-transparent"
      listClass="p-1"
      itemClass="h-6 flex-row items-center gap-2 rounded-(--radius-control) px-2 text-base text-popover-foreground hover:bg-glass-wash focus:bg-glass-wash focus:text-foreground selected:bg-glass-wash-selected selected:text-foreground focus-visible:ring-2 focus-visible:ring-ring disabled:opacity-50"
      groupClass="px-2 py-1 text-sm font-medium text-muted-foreground"
      searchClass="h-7 rounded-(--radius-control) border border-input bg-card px-2 text-base text-foreground placeholder:text-muted-foreground focus-visible:ring-2 focus-visible:ring-ring"
    />
  );
}
