import { Text, View } from "nsh";
import type { JSX } from "nsh";
import { Dialog as BaseDialog } from "nsh/base";
import { IconButton } from "./IconButton";
import { glassClass, glassStyle } from "./glassMaterial";
import { motion } from "./motion";
import { cn } from "./cn";
import { t } from "nsh/i18n";

export type DialogSize = "sm" | "md" | "lg";

export interface DialogProps {
  open: boolean;
  onOpenChange: (event: { open: boolean }) => void;
  title: string;
  description?: string;
  children?: JSX.Element;
  footer?: JSX.Element;
  size?: DialogSize;
  role?: "dialog" | "alertdialog";
  closeOnEscape?: boolean;
  closeOnBackdropPress?: boolean;
  accessibilityLabel?: string;
  class?: string;
}

const widths: Record<DialogSize, string> = {
  sm: "w-[360px]",
  md: "w-[440px]",
  lg: "w-[560px]",
};

/** A glass dialog wrapping nsh/base Dialog, with a title, description, body and footer slot. */
export function Dialog(props: DialogProps) {
  return (
    <BaseDialog
      open={props.open}
      onOpenChange={({ open }) => props.onOpenChange({ open })}
      animation="fade"
      role={props.role}
      closeOnEscape={props.closeOnEscape}
      closeOnBackdropPress={props.closeOnBackdropPress}
      accessibilityLabel={props.accessibilityLabel ?? props.title}
      accessibilityDescription={props.description}
      backdropClass="bg-overlay-scrim"
      class={cn(
        glassClass("overlay", "floating"),
        "m-auto max-w-[92%] flex-col gap-4 p-5 text-popover-foreground",
        widths[props.size ?? "md"],
        motion.overlay,
        props.class,
      )}
      style={glassStyle("overlay")}
    >
      <View class="flex-row items-start justify-between gap-4">
        <View class="flex-1 gap-1.5">
          <Text role="header" class="text-lg font-semibold text-popover-foreground">
            {props.title}
          </Text>
          <If when={props.description}>
            {(description) => <Text class="text-base text-muted-foreground">{description()}</Text>}
          </If>
        </View>
        <IconButton
          icon="x"
          variant="ghost"
          size="sm"
          accessibilityLabel={t("ui.close")}
          onPress={() => props.onOpenChange({ open: false })}
        />
      </View>
      <If when={props.children}>{(content) => content()}</If>
      <If when={props.footer}>{(footer) => footer()}</If>
    </BaseDialog>
  );
}
