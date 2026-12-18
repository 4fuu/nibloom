import { Text, View, type JSX } from "nsh";
import { IconButton } from "./IconButton";
import { cn } from "./cn";
import { t } from "nsh/i18n";

export interface BottomPanelProps {
  title?: string;
  header?: JSX.Element;
  onClose?: () => void;
  class?: string;
  children?: JSX.Element;
}

/** The solid bottom panel (terminal, problems, output) docked inside the editor card. */
export function BottomPanel(props: BottomPanelProps) {
  return (
    <View class={cn("flex-col overflow-hidden bg-card text-card-foreground", props.class)}>
      <View class="h-8 shrink-0 flex-row items-center justify-between gap-2 border-b border-border px-3">
        <If when={props.header}>{(header) => header()}</If>
        <If when={!props.header && props.title}>
          <Text class="text-sm font-medium text-muted-foreground">{props.title}</Text>
        </If>
        <View class="flex-1" />
        <If when={props.onClose}>
          <IconButton
            icon="x"
            variant="ghost"
            size="sm"
            accessibilityLabel={t("ui.close")}
            onPress={() => props.onClose?.()}
          />
        </If>
      </View>
      <View class="flex-1 min-h-0 flex-col overflow-hidden">
        <If when={props.children}>{(content) => content()}</If>
      </View>
    </View>
  );
}
