import { Text, View } from "nsh";
import type { JSX } from "nsh";
import { Command as BaseCommand, Dialog as BaseDialog } from "nsh/base";
import type { CommandEntry, CommandGroup, CommandItem } from "nsh/base";
import { Icon } from "./Icon";
import { Kbd } from "./Kbd";
import { glassClass, glassStyle } from "./glassMaterial";
import { motion } from "./motion";
import { cn } from "./cn";
import { t } from "nsh/i18n";

export type { CommandEntry, CommandGroup, CommandItem };

export interface CommandPaletteProps {
  open: boolean;
  onOpenChange: (event: { open: boolean }) => void;
  items: CommandItem[];
  onSelect: (event: { id: string }) => void;
  query?: string | null;
  onQueryChange?: (event: { query: string }) => void;
  placeholder?: string;
  searchable?: boolean;
  loading?: boolean;
  accessibilityLabel?: string;
  searchAccessibilityLabel?: string;
  header?: JSX.Element;
  footer?: JSX.Element;
  empty?: JSX.Element;
  renderItem?: (entry: CommandEntry) => JSX.Element;
  renderGroup?: (group: CommandGroup) => JSX.Element;
  class?: string;
}

/** A command palette: a glass dialog in the centre of the window wrapping nsh/base Command. */
export function CommandPalette(props: CommandPaletteProps) {
  return (
    <BaseDialog
      open={props.open}
      onOpenChange={({ open }) => props.onOpenChange({ open })}
      animation="fade"
      testID="command-palette"
      closeOnBackdropPress
      closeOnEscape
      accessibilityLabel={props.accessibilityLabel ?? t("shell.palette.title")}
      backdropClass="bg-overlay-scrim"
      class={cn(
        glassClass("overlay", "floating"),
        "m-auto w-[560px] max-w-[92%] overflow-hidden p-0 text-popover-foreground",
        motion.overlay,
        props.class,
      )}
      style={glassStyle("overlay")}
    >
      <BaseCommand
        items={props.items}
        query={props.query}
        onQueryChange={props.onQueryChange}
        placeholder={props.placeholder ?? t("shell.palette.placeholder")}
        searchable={props.searchable}
        loading={props.loading}
        accessibilityLabel={props.accessibilityLabel ?? t("shell.palette.title")}
        searchAccessibilityLabel={props.searchAccessibilityLabel ?? t("shell.palette.search")}
        onSelect={props.onSelect}
        onCancel={() => props.onOpenChange({ open: false })}
        autoFocus
        class="w-full bg-transparent"
        searchBarClass="flex-row items-center gap-2 border-b border-glass-edge px-3 py-2"
        searchClass="h-8 flex-1 rounded-(--radius-control) px-1 bg-transparent text-base text-foreground placeholder:text-muted-foreground focus-visible:ring-2 focus-visible:ring-ring"
        searchPrefix={<Icon name="search" size={16} class="text-muted-foreground" />}
        searchSuffix={<Kbd class="shrink-0">{t("shell.palette.keyEscape")}</Kbd>}
        listClass="max-h-80 p-1"
        itemClass="group flex-row items-center gap-2 rounded-(--radius-control) px-2 py-1.5 text-base text-popover-foreground hover:bg-glass-wash focus:bg-glass-wash active:bg-glass-wash-strong checked:bg-glass-wash-selected disabled:opacity-50"
        groupClass="px-2 py-1.5 text-xs font-medium text-muted-foreground"
        separatorClass="mx-1 my-1 h-px bg-border"
        empty={
          props.empty ?? (
            <Text class="px-3 py-6 text-center text-sm text-muted-foreground">
              {t("shell.palette.empty")}
            </Text>
          )
        }
        header={props.header}
        footer={
          props.footer ?? (
            <View class="flex-row items-center gap-3 border-t border-glass-edge px-3 py-2">
              <View class="flex-row items-center gap-1.5">
                <Kbd>{t("shell.palette.keyUp")}</Kbd>
                <Kbd>{t("shell.palette.keyDown")}</Kbd>
                <Text class="text-xs text-muted-foreground">{t("shell.palette.hintNavigate")}</Text>
              </View>
              <View class="flex-row items-center gap-1.5">
                <Kbd>{t("shell.palette.keyEnter")}</Kbd>
                <Text class="text-xs text-muted-foreground">{t("shell.palette.hintSelect")}</Text>
              </View>
              <View class="flex-row items-center gap-1.5">
                <Kbd>{t("shell.palette.keyEscape")}</Kbd>
                <Text class="text-xs text-muted-foreground">{t("shell.palette.hintClose")}</Text>
              </View>
            </View>
          )
        }
        renderItem={(entry) => (
          <View class="flex-1 flex-row items-center gap-2">
            <Text class="flex-1 text-base text-popover-foreground">{entry.label}</Text>
            <If when={entry.shortcutLabel}>
              {(shortcut) => <Text class="font-mono text-xs text-muted-foreground">{shortcut()}</Text>}
            </If>
            <If when={entry.checked}>
              <Icon name="check" size={16} class="text-primary" />
            </If>
          </View>
        )}
        renderGroup={props.renderGroup}
      />
    </BaseDialog>
  );
}
