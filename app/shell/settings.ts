import { signal } from "nsh";
import { Storage } from "nsh";
import type { LocalizedText } from "./types";

export type SettingType = "string" | "boolean" | "number" | "select";

export interface SettingOption {
  value: string;
  label: LocalizedText;
}

export interface SettingDefinition {
  key: string;
  type: SettingType;
  default: unknown;
  title: LocalizedText;
  description?: LocalizedText;
  options?: readonly SettingOption[];
}

export interface SettingsArea {
  id: string;
  title: LocalizedText;
  settings: SettingDefinition[];
}

export interface SettingRegistration {
  key: string;
  area: string;
  definition: SettingDefinition;
}

const STORAGE_KEY = "winc.settings.v1";

const schema = new Map<string, SettingRegistration>();
const areas = new Map<string, SettingsArea>();
const values = signal<Record<string, unknown>>({});
const ready = signal(false);
const listeners = new Map<string, Set<(value: unknown) => void>>();
let loading: Promise<void> | null = null;

function validate(definition: SettingDefinition, value: unknown): void {
  const def = definition.default;
  switch (definition.type) {
    case "string":
      if (typeof value !== "string") throw new TypeError(`${definition.key} must be a string`);
      break;
    case "boolean":
      if (typeof value !== "boolean") throw new TypeError(`${definition.key} must be a boolean`);
      break;
    case "number":
      if (typeof value !== "number" || !Number.isFinite(value)) {
        throw new TypeError(`${definition.key} must be a finite number`);
      }
      break;
    case "select": {
      const allowed = (definition.options ?? []).map((option) => option.value);
      if (typeof value !== "string" || !allowed.includes(value)) {
        throw new TypeError(`${definition.key} must be one of ${allowed.join(", ")}`);
      }
      break;
    }
  }
  if (typeof value !== typeof def && !(definition.type === "select" && typeof def === "string")) {
    throw new TypeError(`${definition.key} does not match its default type`);
  }
}

function notify(key: string, value: unknown) {
  listeners.get(key)?.forEach((listener) => listener(value));
  listeners.get("*")?.forEach((listener) => listener(value));
}

function writeValues(next: Record<string, unknown>, changedKeys: string[]) {
  values.set(next);
  for (const key of changedKeys) notify(key, next[key]);
  void persist(next);
}

let persistScheduled = false;
function persist(next: Record<string, unknown>) {
  if (persistScheduled) return;
  persistScheduled = true;
  queueMicrotask(() => {
    persistScheduled = false;
    Storage.setItem(STORAGE_KEY, JSON.stringify(values())).catch((error) => {
      console.error("winc: couldn't save settings", error);
    });
  });
}

function registerArea(area: string, title: LocalizedText, settings: SettingDefinition[]) {
  const existing = areas.get(area);
  const nextSettings = existing ? [...existing.settings] : [];
  for (const definition of settings) {
    validate(definition, definition.default);
    const index = nextSettings.findIndex((entry) => entry.key === definition.key);
    if (index >= 0) nextSettings[index] = definition;
    else nextSettings.push(definition);
    schema.set(definition.key, { key: definition.key, area, definition });
  }
  areas.set(area, { id: area, title, settings: nextSettings });
}

function load(): Promise<void> {
  if (loading) return loading;
  loading = (async () => {
    try {
      const stored = await Storage.getItem(STORAGE_KEY);
      if (stored) {
        const parsed = JSON.parse(stored) as Record<string, unknown>;
        const current = values();
        const next: Record<string, unknown> = { ...current };
        const changed: string[] = [];
        for (const registration of schema.values()) {
          const key = registration.key;
          if (Object.prototype.hasOwnProperty.call(parsed, key)) {
            try {
              validate(registration.definition, parsed[key]);
              if (next[key] !== parsed[key]) {
                next[key] = parsed[key];
                changed.push(key);
              }
            } catch (error) {
              console.warn(`winc: ignoring stored setting ${key}`, error);
            }
          }
        }
        if (changed.length) {
          values.set(next);
          for (const key of changed) notify(key, next[key]);
        }
      }
    } catch (error) {
      console.warn("winc: couldn't load settings", error);
    } finally {
      ready.set(true);
    }
  })();
  return loading;
}

function get<T = unknown>(key: string): T {
  const registration = schema.get(key);
  const current = values();
  if (registration && Object.prototype.hasOwnProperty.call(current, key)) {
    return current[key] as T;
  }
  if (!registration) throw new Error(`Unknown setting: ${key}`);
  return registration.definition.default as T;
}

function set(key: string, value: unknown) {
  const registration = schema.get(key);
  if (!registration) throw new Error(`Unknown setting: ${key}`);
  validate(registration.definition, value);
  const current = values();
  if (current[key] === value) return;
  writeValues({ ...current, [key]: value }, [key]);
}

function subscribe(key: string, listener: (value: unknown) => void): () => void {
  const setForKey = listeners.get(key) ?? new Set();
  setForKey.add(listener);
  listeners.set(key, setForKey);
  return () => {
    setForKey.delete(listener);
    if (!setForKey.size) listeners.delete(key);
  };
}

export const settings = {
  registerArea,
  load,
  get,
  set,
  subscribe,
  /** Whether the stored values finished loading. */
  ready: () => ready(),
  schema: () => Array.from(schema.values()),
  areas: () => Array.from(areas.values()),
  /** The raw current values, for diagnostics and tests. */
  snapshot: () => values(),
};
