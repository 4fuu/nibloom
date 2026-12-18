import { Text, View, type JSX } from "nsh";
import { Glass } from "./GlassSurface";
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

/** The floating glass bottom panel (terminal, problems, output). */
export function BottomPanel(props: BottomPanelProps) {
  return (
    <Glass variant="surface" class={cn("flex-col overflow-hidden", props.class)}>
      <View class="h-8 flex-row items-center justify-between gap-2 border-b border-glass-edge px-3">
        <If when={props.header}>
          {(header) => header()}
        </If>
        <If when={!props.header && props.title}>
          <Text class="text-xs font-medium text-muted-foreground">{props.title}</Text>
        </If>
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
      <View class="flex-1 overflow-hidden">
        <If when={props.children}>{(content) => content()}</If>
      </View>
    </Glass>
  );
}
