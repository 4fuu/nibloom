import { keymap, Text, View } from "nsh";
import type { JSX } from "nsh";
import { Menu as BaseMenu, MenuItem as BaseMenuItem, MenuSeparator as BaseMenuSeparator, Submenu as BaseSubmenu } from "nsh/base";
import type { Align, Placement } from "nsh/base";
import { glassPopupClass, glassPopupStyle } from "./glassMaterial";
import { Icon } from "./Icon";
import { cn } from "./cn";
import { motion } from "./motion";

export interface MenuProps {
  trigger: JSX.Element;
  open?: boolean | null;
  onOpenChange?: (event: { open: boolean }) => void;
  placement?: Placement;
  align?: Align;
  offset?: number;
  closeOnPressOutside?: boolean;
  children?: JSX.Element;
  class?: string;
}

export function Menu(props: MenuProps) {
  return (
    <BaseMenu
      trigger={props.trigger}
      open={props.open}
      onOpenChange={props.onOpenChange ? (event) => props.onOpenChange?.({ open: event.open }) : undefined}
      placement={props.placement}
      align={props.align}
      offset={props.offset ?? 4}
      closeOnPressOutside={props.closeOnPressOutside}
      popupClass={cn(glassPopupClass("popup"), "min-w-40", props.class)}
      popupStyle={glassPopupStyle()}
      popupStartingClass={motion.popupStarting}
      popupEndingClass={motion.popupEnding}
      backdropClass="bg-transparent"
    >
      {props.children}
    </BaseMenu>
  );
}

const itemClass =
  `h-6 flex-row items-center rounded-(--radius-control) px-2 text-base text-popover-foreground ` +
  `hover:bg-glass-wash focus:bg-glass-wash active:bg-glass-wash-strong ` +
  `checked:bg-glass-wash-selected focus-visible:ring-2 focus-visible:ring-ring data-destructive:text-destructive disabled:opacity-50 ${motion.fast}`;

export interface MenuItemProps {
  children?: JSX.Element;
  label?: string;
  shortcut?: string;
  onSelect?: () => void;
  disabled?: boolean;
  checked?: boolean;
  destructive?: boolean;
  accessibilityLabel?: string;
  accessibilityDescription?: string;
  closeOnSelect?: boolean;
  role?: "menuitem" | "menuitemcheckbox" | "menuitemradio";
  indicator?: JSX.Element;
}

export function MenuItem(props: MenuItemProps) {
  return (
    <BaseMenuItem
      onSelect={props.onSelect}
      disabled={props.disabled}
      checked={props.checked}
      destructive={props.destructive}
      accessibilityLabel={props.accessibilityLabel}
      accessibilityDescription={props.accessibilityDescription}
      closeOnSelect={props.closeOnSelect}
      role={props.role}
      class={itemClass}
      indicatorClass="size-4 items-center justify-center text-primary opacity-0 checked:opacity-100"
      indicator={props.checked !== undefined ? (props.indicator ?? <Icon name="check" size={16} />) : undefined}
    >
      <View class="flex-1 flex-row items-center justify-between gap-3">
        <If when={props.label}>
          {(label) => <Text class="flex-1 text-base text-popover-foreground">{label()}</Text>}
        </If>
        <If when={props.children}>{(content) => content()}</If>
        <If when={props.shortcut}>
          {(shortcut) => <Text class="font-mono text-sm text-muted-foreground">{keymap.label(shortcut())}</Text>}
        </If>
      </View>
    </BaseMenuItem>
  );
}

export interface MenuSeparatorProps {
  class?: string;
}

export function MenuSeparator(props: MenuSeparatorProps) {
  return <BaseMenuSeparator class={cn("mx-1.5 my-1 h-px bg-border", props.class)} />;
}

export interface SubmenuProps {
  trigger: JSX.Element;
  back?: JSX.Element;
  open?: boolean | null;
  onOpenChange?: (event: { open: boolean }) => void;
  disabled?: boolean;
  children?: JSX.Element;
}

export function Submenu(props: SubmenuProps) {
  return (
    <BaseSubmenu
      trigger={props.trigger}
      back={props.back}
      open={props.open}
      onOpenChange={props.onOpenChange ? (event) => props.onOpenChange?.({ open: event.open }) : undefined}
      disabled={props.disabled}
    >
      {props.children}
    </BaseSubmenu>
  );
}

export interface SubmenuRowProps {
  label: string;
}

/** The standard row that opens a cascading submenu. */
export function SubmenuRow(props: SubmenuRowProps) {
  return (
    <View class={cn(itemClass, "justify-between")}>
      <Text class="flex-1 text-base text-popover-foreground">{props.label}</Text>
      <Icon name="chevron-right" size={16} class="text-muted-foreground" />
    </View>
  );
}
