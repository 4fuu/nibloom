import { effect, locale } from "nsh";
import { setLocale, t } from "nsh/i18n";
import { settings } from "./settings";

export type LanguageMode = "system" | "en" | "zh-CN" | "zh-TW";

export const LANGUAGE_SETTING_KEY = "appearance.language";

let registered = false;

export function registerLanguageSettings() {
  if (registered) return;
  registered = true;
  settings.registerArea("appearance", () => t("shell.settings.appearance.title"), [
    {
      key: LANGUAGE_SETTING_KEY,
      type: "select",
      default: "system",
      title: () => t("shell.settings.language.language"),
      description: () => t("shell.settings.language.language"),
      options: [
        { value: "system", label: () => t("shell.settings.language.system") },
        { value: "en", label: () => t("shell.settings.language.en") },
        { value: "zh-CN", label: () => t("shell.settings.language.zhCN") },
        { value: "zh-TW", label: () => t("shell.settings.language.zhTW") },
      ],
    },
  ]);
}

export const language = {
  mode(): LanguageMode {
    return settings.get<LanguageMode>(LANGUAGE_SETTING_KEY);
  },
  /** The tag currently shown (for display and tests). */
  current(): string {
    return locale();
  },
  setMode(mode: LanguageMode): void {
    settings.set(LANGUAGE_SETTING_KEY, mode);
    apply(mode);
  },
  start(): void {
    registerLanguageSettings();
    effect(() => {
      const mode = settings.get<LanguageMode>(LANGUAGE_SETTING_KEY);
      if (mode === "system") setLocale(null);
      else setLocale(mode);
    });
  },
};

function apply(mode: LanguageMode) {
  if (mode === "system") setLocale(null);
  else setLocale(mode);
}
