import { Text, type JSX } from "nsh";
import { Tab, Tabs } from "nsh/base";
import { Glass } from "./GlassSurface";
import { Icon, type IconName } from "./Icon";
import { cn } from "./cn";
import { motion } from "./motion";

export interface TabItem {
  id: string;
  title: string | (() => string);
  icon?: IconName;
  disabled?: boolean;
}

export interface TabStripProps {
  tabs: TabItem[];
  activeId: string | null;
  onSelect: (event: { id: string }) => void;
  leading?: JSX.Element;
  trailing?: JSX.Element;
  accessibilityLabel: string;
  testID?: string;
  class?: string;
}

function titleOf(tab: TabItem): string {
  return typeof tab.title === "function" ? tab.title() : tab.title;
}

/** The floating glass tab strip; the active indicator slides natively between tabs. */
export function TabStrip(props: TabStripProps) {
  return (
    <Glass
      variant="surface"
      testID={props.testID}
      class={cn("flex-row items-center gap-1 px-1.5 py-1", props.class)}
    >
      <If when={props.leading}>{(slot) => slot()}</If>
      <Tabs
        class="flex-1 flex-row items-center gap-0.5"
        accessibilityLabel={props.accessibilityLabel}
        indicatorClass="inset-y-1 rounded-(--radius-control) bg-glass-wash-strong"
      >
        <Each of={props.tabs} key={(tab) => tab.id}>
          {(tab) => (
            <Tab
              selected={tab().id === props.activeId}
              disabled={tab().disabled}
              onPress={() => props.onSelect({ id: tab().id })}
              class={cn(
                "h-7 flex-row items-center gap-2 rounded-(--radius-control) px-3 text-sm text-muted-foreground ",
                "hover:bg-glass-wash hover:text-foreground active:bg-glass-wash-strong",
                "selected:font-medium selected:text-foreground",
                "focus-visible:ring-2 focus-visible:ring-ring disabled:opacity-50",
                motion.fast,
              )}
            >
              <If when={tab().icon}>
                {(icon) => <Icon name={icon()} size={16} />}
              </If>
              <Text class="text-sm">{titleOf(tab())}</Text>
            </Tab>
          )}
        </Each>
      </Tabs>
      <If when={props.trailing}>{(slot) => slot()}</If>
    </Glass>
  );
}
