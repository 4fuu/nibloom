import { Text, View, type JSX } from "nsh";
import { Icon, type IconName } from "./Icon";
import { cn } from "./cn";

export interface EmptyStateProps {
  icon?: IconName;
  title: string;
  description?: string;
  action?: JSX.Element;
  class?: string;
}

/** A quiet centred state with an icon, title, explanation and optional action. */
export function EmptyState(props: EmptyStateProps) {
  return (
    <View class={cn("flex-1 flex-col items-center justify-center gap-2 p-6 text-center", props.class)}>
      <If when={props.icon}>
        {(icon) => <Icon name={icon()} size={20} class="text-muted-foreground" />}
      </If>
      <Text class="text-base font-medium text-foreground">{props.title}</Text>
      <If when={props.description}>
        {(description) => <Text class="max-w-72 text-sm text-muted-foreground">{description()}</Text>}
      </If>
      <If when={props.action}>{(action) => action()}</If>
    </View>
  );
}
