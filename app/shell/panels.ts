import type { JSX } from "nsh";
import { signal } from "nsh";
import { modules } from "./modules";
import type { LocalizedText, PanelPlacement } from "./types";
import type { IconName } from "../ui/Icon";

export interface PanelDefinition {
  id: string;
  title: LocalizedText;
  icon: IconName;
  placement: PanelPlacement;
  content: () => JSX.Element;
}

export interface RegisteredPanel extends PanelDefinition {
  moduleId: string;
  order: number;
}

interface StoredPanel extends PanelDefinition {
  moduleId: string;
  order: number;
}

const stored = new Map<string, StoredPanel>();
const version = signal(0);
const activeByPlacement = signal<Record<PanelPlacement, string | null>>({ sidebar: null, bottom: null });
const focusedPlacement = signal<PanelPlacement>("sidebar");
let nextOrder = 0;

function bump() {
  version.set(version() + 1);
}

export function registerPanel(moduleId: string, definition: PanelDefinition): void {
  const existing = stored.get(definition.id);
  stored.set(definition.id, {
    ...definition,
    moduleId,
    order: existing ? existing.order : nextOrder++,
  });
  bump();
}

export function panelList(placement?: PanelPlacement): RegisteredPanel[] {
  version();
  const enabledNow = new Set(modules.list().filter((module) => module.enabled).map((module) => module.id));
  return Array.from(stored.values())
    .filter((panel) => enabledNow.has(panel.moduleId))
    .filter((panel) => placement === undefined || panel.placement === placement)
    .sort((a, b) => a.order - b.order);
}

export function setActivePanel(placement: PanelPlacement, id: string | null): void {
  activeByPlacement.set({ ...activeByPlacement(), [placement]: id });
}

export function setFocusedPlacement(placement: PanelPlacement): void {
  focusedPlacement.set(placement);
}

export function activePanel(placement: PanelPlacement): RegisteredPanel | null {
  const panels = panelList(placement);
  const wanted = activeByPlacement()[placement];
  return panels.find((panel) => panel.id === wanted) ?? panels[0] ?? null;
}

export function activePanelId(placement: PanelPlacement): string | null {
  return activePanel(placement)?.id ?? null;
}

export function focusedPanelId(): string | null {
  version();
  const placement = focusedPlacement();
  return activePanelId(placement) ?? activePanelId("sidebar") ?? activePanelId("bottom");
}

export function focusedPlacementValue(): PanelPlacement {
  return focusedPlacement();
}

export const panels = {
  register: registerPanel,
  list: panelList,
  setActive: setActivePanel,
  active: activePanel,
  activeId: activePanelId,
  setFocusedPlacement,
  focusedPlacement: focusedPlacementValue,
  focusedId: focusedPanelId,
};
