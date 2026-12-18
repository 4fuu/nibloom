import { t } from "nsh/i18n";
import { commands } from "./commands";
import { bottomOpen, paletteOpen, sidebarOpen, viewMode } from "./state";
import { theme } from "./theme";

/** Registers the shell's own global commands (the "core" module is always on). */
export function registerShellCommands(): void {
  commands.register("core", {
    id: "shell.palette.open",
    title: () => t("shell.commands.openPalette"),
    keys: ["mod+k", "mod+shift+p"],
    scope: "global",
    run: () => paletteOpen.set(true),
  });
  commands.register("core", {
    id: "shell.review.open",
    title: () => t("shell.commands.openReview"),
    scope: "global",
    when: () => viewMode() !== "review",
    run: () => viewMode.set("review"),
  });
  commands.register("core", {
    id: "shell.review.close",
    title: () => t("shell.commands.backToEditor"),
    scope: "global",
    when: () => viewMode() === "review",
    run: () => viewMode.set("editor"),
  });
  commands.register("core", {
    id: "shell.sidebar.toggle",
    title: () => t("shell.commands.toggleSidebar"),
    scope: "global",
    run: () => sidebarOpen.update((open) => !open),
  });
  commands.register("core", {
    id: "shell.bottom.toggle",
    title: () => t("shell.commands.toggleBottom"),
    scope: "global",
    run: () => bottomOpen.update((open) => !open),
  });
  commands.register("core", {
    id: "shell.theme.light",
    title: () => t("shell.commands.themeDaylight"),
    scope: "global",
    run: () => theme.setMode("winc-daylight"),
  });
  commands.register("core", {
    id: "shell.theme.ricePaper",
    title: () => t("shell.commands.themeRicePaper"),
    scope: "global",
    run: () => theme.setMode("winc-rice-paper"),
  });
  commands.register("core", {
    id: "shell.theme.dark",
    title: () => t("shell.commands.themeNightFlight"),
    scope: "global",
    run: () => theme.setMode("winc-night-flight"),
  });
  commands.register("core", {
    id: "shell.theme.distantHills",
    title: () => t("shell.commands.themeDistantHills"),
    scope: "global",
    run: () => theme.setMode("winc-distant-hills"),
  });
  commands.register("core", {
    id: "shell.theme.system",
    title: () => t("shell.commands.themeSystem"),
    scope: "global",
    run: () => theme.setMode("system"),
  });
}
