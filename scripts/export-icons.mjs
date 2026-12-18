#!/usr/bin/env node
// Exports the Kubai line icons the app uses into assets/icons/ as static SVG,
// and writes assets/icons/index.ts, the name -> asset map the Icon component
// imports.
//
//   node scripts/export-icons.mjs [--source <kubai-icons checkout>]
//
// The checkout defaults to $KUBAI_ICONS or .amp/in/orb-backup/kubai-icons and is
// cloned at the pinned revision when missing. To add an icon, put its name in
// NAMES and run the script again; the exporter fails on a name it does not
// know.
import { execFileSync } from "node:child_process";
import fs from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";

const REVISION = "bf69105c8856fa7157192b088a6c6410e08fb282";
const STROKE = 1.75;
const COLOR = "#1E2235";

// Every icon the app's interface uses, by Kubai name.
const NAMES = [
  // Files and folders
  "file", "file-text", "file-code", "file-plus", "file-minus", "file-check", "file-x", "file-search",
  "file-lock", "file-diff", "file-type", "file-warning", "file-terminal", "file-image", "file-video",
  "file-audio", "file-spreadsheet", "file-archive", "file-chart", "file-stack", "file-symlink",
  "file-scan", "folder", "folder-open", "folder-plus", "folder-minus", "folder-check", "folder-x",
  "folder-search", "folder-lock", "folder-code", "folder-git", "folders", "files", "archive", "inbox",
  "save", "save-all", "download", "upload", "cloud-upload", "cloud-download", "trash",
  // Editing
  "pencil", "pen", "eraser", "copy", "scissors", "clipboard", "clipboard-paste", "clipboard-check", "undo",
  "redo", "replace", "replace-all", "search", "search-code", "search-check", "search-x", "filter",
  "sort", "case-sensitive", "case-upper", "case-lower", "whole-word", "regex", "wrap-text", "indent",
  "outdent", "list", "list-ordered", "list-checks", "list-view", "quote", "brackets", "text-cursor",
  "type", "text-size", "heading", "bold", "italic", "underline", "strikethrough", "align-left",
  "table-of-contents", "line-height",
  // Layout and panels
  "app-window", "layout-dashboard", "layout-grid", "layout-list", "layout-template", "sidebar",
  "panel-left-open", "panel-left-close", "panel-right", "panel-right-open", "panel-right-close",
  "panel-top-open", "panel-top-close", "panel-bottom", "panel-bottom-open", "panel-bottom-close",
  "split", "split-view", "columns", "rows", "tab-group", "sheet", "fullscreen", "maximize", "minimize", "square",
  "grid", "kanban", "gallery-view",
  // Git
  "git-branch", "git-branch-plus", "git-commit", "git-commit-vertical", "git-merge", "git-merge-conflict",
  "git-fork", "git-graph", "git-pull-request", "git-pull-request-create", "git-pull-request-draft",
  "git-pull-request-closed", "git-compare", "git-compare-arrows", "diff", "merge", "logs", "tag", "tags",
  // Terminal, run and debug
  "terminal", "play", "pause", "stop", "record", "step-forward", "step-back", "fast-forward", "rewind",
  "skip-forward", "skip-back", "repeat", "shuffle", "loader", "activity", "gauge", "bug", "flask",
  "rocket", "zap",
  // Language features
  "lightbulb", "lightbulb-off", "sparkles", "info", "circle-alert", "triangle-alert", "circle-check",
  "circle-x", "circle-help", "circle-plus", "circle-minus", "ban", "book", "book-open", "book-text",
  "globe", "globe-code", "languages", "palette", "regex",
  // Remote and plugins
  "server", "cloud", "wifi", "plug", "key", "key-round", "lock", "lock-open", "shield", "user", "users",
  "user-cog", "puzzle", "package", "cube", "bot", "bot-off", "link", "link-2", "unlink", "external-link",
  "share", "send",
  // Settings and navigation
  "settings", "sliders", "toggle", "toggle-left", "switch-camera", "menu", "more-horizontal",
  "more-vertical", "command", "option", "keyboard", "mouse", "monitor", "laptop", "desktop", "smartphone",
  "sun", "moon", "star", "star-half", "bookmark", "flag", "pin", "history", "clock", "calendar", "bell",
  "circle-help", "home", "door", "power", "log-in", "log-out", "rotate-cw", "rotate-ccw", "sync",
  // Arrows and marks
  "arrow-up", "arrow-down", "arrow-left", "arrow-right", "arrow-up-down", "arrow-left-right",
  "chevron-up", "chevron-down", "chevron-left", "chevron-right", "chevrons-up", "chevrons-down",
  "corner-down-right", "check", "x", "plus", "minus", "checkbox", "eye", "eye-off", "focus", "zoom-in",
  "zoom-out", "image", "images", "video", "music", "mic", "volume", "printer", "hard-drive", "cpu",
  "usb", "chart-bar", "chart-line", "chart-pie", "trending-up", "map-pin", "navigation", "compass",
];

const root = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "..");
const args = process.argv.slice(2);
const sourceArg = args.includes("--source") ? args[args.indexOf("--source") + 1] : undefined;
const source = path.resolve(sourceArg ?? process.env.KUBAI_ICONS ?? path.join(root, ".amp/in/orb-backup/kubai-icons"));
const out = path.join(root, "assets/icons");

if (!fs.existsSync(path.join(source, "styles/line/export.mjs"))) {
  fs.mkdirSync(path.dirname(source), { recursive: true });
  execFileSync("git", ["clone", "--quiet", "https://github.com/kubai087/kubai-icons.git", source], { stdio: "inherit" });
}
execFileSync("git", ["-C", source, "checkout", "--quiet", REVISION], { stdio: "inherit" });

fs.rmSync(out, { recursive: true, force: true });
fs.mkdirSync(out, { recursive: true });
const names = [...new Set(NAMES)].sort();
execFileSync(
  "node",
  [path.join(source, "styles/line/export.mjs"), "--only", names.join(","), "--stroke", String(STROKE), "--color", COLOR, "--size", "24", "--out", out],
  { stdio: "inherit" },
);

const ident = (name) => name.replace(/(?:^|-)([a-z0-9])/g, (_, c) => c.toUpperCase());
const lines = [
  "// Generated by scripts/export-icons.mjs: do not edit.",
  "// Kubai Icons (https://icons.kubai.design), line style, MIT License.",
  ...names.map((name) => `import ${ident(name)} from "./${name}.svg";`),
  "",
  "export const icons = {",
  ...names.map((name) => `  "${name}": ${ident(name)},`),
  "} as const;",
  "",
  "export type IconName = keyof typeof icons;",
  "",
];
fs.writeFileSync(path.join(out, "index.ts"), lines.join("\n"));
console.log(`${names.length} icons in assets/icons`);
