import { colorScheme, effect, setColorScheme, setTheme } from "nsh";
import { t, type TranslationKey } from "nsh/i18n";
import { settings } from "./settings";
import { buildSystemTheme, buildWincTheme, type WincThemeId } from "./themes";

export type ThemeMode = "system" | WincThemeId;

export const THEME_SETTING_KEY = "appearance.theme";

export interface ThemeChoice {
  value: ThemeMode;
  labelKey: TranslationKey;
  /** The forced appearance of a fixed Winc theme, or null to follow the system. */
  appearance: "light" | "dark" | null;
}

export const THEME_CHOICES: readonly ThemeChoice[] = [
  { value: "system", labelKey: "shell.settings.appearance.themeSystem", appearance: null },
  { value: "winc-daylight", labelKey: "shell.settings.appearance.themeDaylight", appearance: "light" },
  { value: "winc-rice-paper", labelKey: "shell.settings.appearance.themeRicePaper", appearance: "light" },
  { value: "winc-night-flight", labelKey: "shell.settings.appearance.themeNightFlight", appearance: "dark" },
  { value: "winc-distant-hills", labelKey: "shell.settings.appearance.themeDistantHills", appearance: "dark" },
];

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
      options: THEME_CHOICES.map((choice) => ({
        value: choice.value,
        label: () => t(choice.labelKey),
      })),
    },
  ]);
}

export const theme = {
  /** The selected theme preference. */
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
  /** Applies the stored theme; call from App's body so the effects are owned. */
  start(): void {
    registerThemeSettings();
    effect(() => {
      const mode = settings.get<ThemeMode>(THEME_SETTING_KEY);
      setTheme(mode === "system" ? buildSystemTheme() : buildWincTheme(mode));
    });
    effect(() => {
      const mode = settings.get<ThemeMode>(THEME_SETTING_KEY);
      const choice = THEME_CHOICES.find((entry) => entry.value === mode);
      setColorScheme(choice?.appearance ?? "system");
    });
  },
};
