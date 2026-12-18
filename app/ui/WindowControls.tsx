import { View } from "nsh";
import { windowState } from "nsh/desktop";
import { t } from "nsh/i18n";
import { IconButton } from "./IconButton";
import { cn } from "./cn";

export interface WindowControlsProps {
  class?: string;
}

/** The app-drawn window buttons for platforms whose title bar is hidden (Linux, Windows). */
export function WindowControls(props: WindowControlsProps) {
  const maximized = () => windowState()?.mode === "maximized";
  return (
    <View class={cn("flex-row items-center gap-(--button-gap) pl-(--button-gap)", props.class)}>
      <IconButton
        icon="minus"
        variant="ghost"
        size="md"
        accessibilityLabel={t("ui.window.minimize")}
        tooltip={t("ui.window.minimize")}
        testID="window-minimize"
        desktop={{ windowDrag: false, windowControl: "minimize" }}
      />
      <IconButton
        icon={maximized() ? "copy" : "square"}
        variant="ghost"
        size="md"
        accessibilityLabel={maximized() ? t("ui.window.restore") : t("ui.window.maximize")}
        tooltip={maximized() ? t("ui.window.restore") : t("ui.window.maximize")}
        testID="window-maximize"
        desktop={{ windowDrag: false, windowControl: "maximize" }}
      />
      <IconButton
        icon="x"
        variant="ghost"
        size="md"
        accessibilityLabel={t("ui.window.close")}
        tooltip={t("ui.window.close")}
        testID="window-close"
        class="hover:bg-destructive hover:text-destructive-foreground active:bg-destructive-active"
        desktop={{ windowDrag: false, windowControl: "close" }}
      />
    </View>
  );
}
