import { signal } from "nsh";

export type ShellView = "editor" | "review";

export const viewMode = signal<ShellView>("editor");
export const paletteOpen = signal(false);
export const sidebarOpen = signal(true);
export const bottomOpen = signal(true);
