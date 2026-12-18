import { Text, View, type JSX } from "nsh";
import { Tab, Tabs } from "nsh/base";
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

/** The tab strip in the editor card's top bar; the active tab indicator slides natively between tabs. */
export function TabStrip(props: TabStripProps) {
  return (
    <View testID={props.testID} class={cn("h-full flex-row items-center", props.class)}>
      <If when={props.leading}>{(slot) => slot()}</If>
      <Tabs
        orientation="horizontal"
        class="flex-1 h-full flex-row items-center gap-(--tab-gap) pl-(--tab-inset)"
        accessibilityLabel={props.accessibilityLabel}
        indicatorClass="inset-y-(--tab-inset) rounded-(--radius-tab) border border-tab-edge bg-tab-fill"
      >
        <Each of={props.tabs} key={(tab) => tab.id}>
          {(tab) => (
            <Tab
              selected={tab().id === props.activeId}
              disabled={tab().disabled}
              onPress={() => props.onSelect({ id: tab().id })}
              desktop={{ windowDrag: false }}
              class={cn(
                "h-(--tab-height) min-w-20 max-w-(--tab-width-max) flex-row items-center gap-1.5 rounded-(--radius-tab) px-2.5 text-base text-muted-foreground",
                "hover:bg-hover hover:text-foreground active:bg-active",
                "selected:font-medium selected:text-foreground",
                "focus-visible:ring-2 focus-visible:ring-ring disabled:opacity-50",
                motion.fast,
              )}
            >
              <If when={tab().icon}>{(icon) => <Icon name={icon()} size={16} />}</If>
              <Text class="truncate text-base">{titleOf(tab())}</Text>
            </Tab>
          )}
        </Each>
      </Tabs>
      <If when={props.trailing}>{(slot) => slot()}</If>
    </View>
  );
}
