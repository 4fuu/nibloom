import { signal } from "nsh";
import { modules } from "./modules";
import { panels } from "./panels";
import type { LocalizedText, PanelPlacement } from "./types";

export type CommandScope = "editor" | "panel" | "global";
export type FocusArea = "editor" | "panel" | "global";

export interface CommandContext {
  focus: FocusArea;
  activePanelId: string | null;
  activePanelPlacement: PanelPlacement;
  moduleEnabled: (id: string) => boolean;
}

export interface CommandDefinition {
  /** Stable id, unique among commands. */
  id: string;
  title: LocalizedText;
  keys?: string | string[];
  when?: (context: CommandContext) => boolean;
  /** editor commands run first with a focused editor, then panel, then global. */
  scope?: CommandScope;
  /** The panel a panel-scoped command belongs to (defaults to any active panel). */
  panelId?: string;
  run: () => void | Promise<void>;
}

export interface RegisteredCommand extends CommandDefinition {
  moduleId: string;
  order: number;
}

export interface ResolvedCommand {
  id: string;
  title: string;
  keys: string[];
  scope: CommandScope;
  moduleId: string;
  order: number;
  run: () => void | Promise<void>;
}

const stored = new Map<string, RegisteredCommand>();
const version = signal(0);
const focusArea = signal<FocusArea>("global");
let nextOrder = 0;

function bump() {
  version.set(version() + 1);
}

function normalizeKeys(keys?: string | string[]): string[] {
  if (keys === undefined) return [];
  return (Array.isArray(keys) ? keys : [keys]).map((key) => key.toLowerCase().trim()).filter(Boolean);
}

export function registerCommand(moduleId: string, definition: CommandDefinition): void {
  const existing = stored.get(definition.id);
  stored.set(definition.id, {
    ...definition,
    moduleId,
    order: existing ? existing.order : nextOrder++,
  });
  bump();
}

export function setFocus(area: FocusArea): void {
  focusArea.set(area);
}

export function focusValue(): FocusArea {
  return focusArea();
}

function contextFor(): CommandContext {
  const focus = focusArea();
  const placement = panels.focusedPlacement();
  const activePanelId = panels.focusedId();
  return {
    focus,
    activePanelId,
    activePanelPlacement: placement,
    moduleEnabled: (id) => modules.enabled(id),
  };
}

function rank(command: RegisteredCommand, context: CommandContext): number {
  const scope = command.scope ?? "global";
  if (scope === "editor") return context.focus === "editor" ? 0 : 1;
  if (scope === "panel") {
    const isActivePanel = command.panelId === undefined || command.panelId === context.activePanelId;
    if (!isActivePanel) return 2;
    return context.focus === "panel" ? 0 : 1;
  }
  return 3;
}

export function commandList(): ResolvedCommand[] {
  version();
  modules.list();
  panels.focusedId();
  const context = contextFor();
  const list: (ResolvedCommand & { rank: number })[] = [];
  for (const command of stored.values()) {
    if (!modules.enabled(command.moduleId)) continue;
    if (command.when && !command.when(context)) continue;
    list.push({
      id: command.id,
      title: typeof command.title === "function" ? command.title() : command.title,
      keys: normalizeKeys(command.keys),
      scope: command.scope ?? "global",
      moduleId: command.moduleId,
      order: command.order,
      run: command.run,
      rank: rank(command, context),
    });
  }
  list.sort((a, b) => a.rank - b.rank || a.order - b.order);
  return list.map(({ rank: _rank, ...command }) => command);
}

export function findCommand(id: string): ResolvedCommand | undefined {
  return commandList().find((command) => command.id === id);
}

export function canRun(id: string): boolean {
  return !!findCommand(id);
}

export function matchKey(keystroke: string, commands: ResolvedCommand[] = commandList()): ResolvedCommand | undefined {
  const normalized = keystroke.toLowerCase().trim();
  return commands.find((command) => command.keys.includes(normalized));
}

export async function executeCommand(id: string): Promise<boolean> {
  const command = findCommand(id);
  if (!command) return false;
  await command.run();
  return true;
}

export const commands = {
  register: registerCommand,
  list: commandList,
  find: findCommand,
  run: executeCommand,
  canRun,
  matchKey,
  setFocus,
  focus: focusValue,
};
