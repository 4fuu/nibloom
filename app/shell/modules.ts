import { signal } from "nsh";
import type { ModuleDefinition, ModuleSummary } from "./types";

export interface ModuleRecord extends ModuleSummary {
  order: number;
}

const records = new Map<string, ModuleRecord>();
const version = signal(0);
const disableListeners = new Set<(id: string) => void>();
let nextOrder = 0;

function bump() {
  version.set(version() + 1);
}

/** Registers a module name; re-registering keeps the existing enabled state. */
export function registerModule(definition: ModuleDefinition): void {
  const existing = records.get(definition.id);
  if (existing) {
    existing.title = definition.title;
    existing.icon = definition.icon;
    bump();
    return;
  }
  records.set(definition.id, {
    id: definition.id,
    title: definition.title,
    icon: definition.icon,
    enabled: definition.defaultEnabled ?? true,
    order: nextOrder++,
  });
  bump();
}

export function enabled(id: string): boolean {
  version();
  const record = records.get(id);
  return record ? record.enabled : true;
}

export function setEnabled(id: string, next: boolean): void {
  const record = records.get(id);
  if (!record || record.enabled === next) return;
  record.enabled = next;
  bump();
  if (!next) {
    disableListeners.forEach((listener) => listener(id));
  }
}

export function moduleList(): ModuleRecord[] {
  version();
  return Array.from(records.values())
    .sort((a, b) => a.order - b.order)
    .map((record) => ({ ...record }));
}

export function onDisabled(listener: (id: string) => void): () => void {
  disableListeners.add(listener);
  return () => disableListeners.delete(listener);
}

export const modules = {
  register: registerModule,
  enabled,
  setEnabled,
  list: moduleList,
  onDisabled,
};
