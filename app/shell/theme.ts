import { colorScheme, effect, setColorScheme } from "nsh";
import { t } from "nsh/i18n";
import { settings } from "./settings";

export type ThemeMode = "system" | "light" | "dark";

export const THEME_SETTING_KEY = "appearance.theme";

let registered = false;

export function registerThemeSettings() {
  if (registered) return;
  registered = true;
  settings.registerArea("appearance", () => t("shell.settings.appearance.title"), [
    {
      key: THEME_SETTING_KEY,
      type: "select",
      default: "system",
      title: () => t("shell.settings.appearance.theme"),
      description: () => t("shell.settings.appearance.theme"),
      options: [
        { value: "system", label: () => t("shell.settings.appearance.themeSystem") },
        { value: "light", label: () => t("shell.settings.appearance.themeLight") },
        { value: "dark", label: () => t("shell.settings.appearance.themeDark") },
      ],
    },
  ]);
}

export const theme = {
  /** The selected preference: system, light or dark. */
  mode(): ThemeMode {
    return settings.get<ThemeMode>(THEME_SETTING_KEY);
  },
  /** The appearance in effect now. */
  effective(): "light" | "dark" {
    return colorScheme();
  },
  setMode(mode: ThemeMode): void {
    settings.set(THEME_SETTING_KEY, mode);
  },
  /** Applies the stored preference; call from App's body so the effect is owned. */
  start(): void {
    registerThemeSettings();
    effect(() => {
      const mode = settings.get<ThemeMode>(THEME_SETTING_KEY);
      if (mode === "light" || mode === "dark") setColorScheme(mode);
      else setColorScheme("system");
    });
  },
};
