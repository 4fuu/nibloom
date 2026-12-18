import type { JSX } from "nsh";
import { commands, type CommandDefinition } from "./commands";
import { jobs, type JobHandle, type JobOptions } from "./jobs";
import { modules } from "./modules";
import { panels, type PanelDefinition } from "./panels";
import { settings, type SettingDefinition } from "./settings";
import type { LocalizedText } from "./types";
import type { IconName } from "../ui/Icon";

export interface FeatureApi {
  /** The feature's module id. */
  readonly moduleId: string;
  /** Register a command. A disabled module's commands disappear. */
  command(definition: CommandDefinition): void;
  /** Register a sidebar or bottom panel. A disabled module's panels disappear. */
  panel(definition: PanelDefinition): void;
  /** Register typed settings under an area. */
  settings(area: string, title: LocalizedText, definitions: SettingDefinition[]): void;
  /** Start a cancellable job owned by this module. */
  startJob(options: JobOptions): JobHandle;
}

export interface FeatureDefinition {
  /** Module id, e.g. "git", "terminal", "example". */
  id: string;
  /** Display name in the module list and command palette grouping. */
  title: LocalizedText;
  icon?: IconName;
  defaultEnabled?: boolean;
  /** Called once when the feature is registered; register its contributions here. */
  setup(api: FeatureApi): void;
}

export function createFeatureApi(moduleId: string, isEnabled: () => boolean): FeatureApi {
  return {
    moduleId,
    command(definition) {
      commands.register(moduleId, definition);
    },
    panel(definition) {
      panels.register(moduleId, definition);
    },
    settings(area, title, definitions) {
      settings.registerArea(area, title, definitions);
    },
    startJob(options) {
      if (!isEnabled()) throw new Error(`Module ${moduleId} is disabled`);
      return jobs.start(moduleId, options);
    },
  };
}

export function registerFeature(definition: FeatureDefinition): void {
  modules.register(definition);
  definition.setup(createFeatureApi(definition.id, () => modules.enabled(definition.id)));
}

export function defineFeature(definition: FeatureDefinition): FeatureDefinition {
  return definition;
}

export type { CommandDefinition, PanelDefinition, SettingDefinition, JSX };
