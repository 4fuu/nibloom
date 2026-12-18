import type { IconName } from "../ui/Icon";

/** A string or a function that reads the current translation reactively. */
export type LocalizedText = string | (() => string);

export type PanelPlacement = "sidebar" | "bottom";

export function resolveText(text: LocalizedText): string {
  return typeof text === "function" ? text() : text;
}

export interface ModuleSummary {
  id: string;
  title: LocalizedText;
  icon?: IconName;
  enabled: boolean;
}

export interface ModuleDefinition {
  id: string;
  title: LocalizedText;
  icon?: IconName;
  defaultEnabled?: boolean;
}
