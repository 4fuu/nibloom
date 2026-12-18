import type { Theme } from "nsh";

export type WincThemeId = "winc-daylight" | "winc-rice-paper" | "winc-night-flight" | "winc-distant-hills";

export interface WincPaletteSource {
  id: WincThemeId;
  dark: boolean;
  frame: string;
  card: string;
  popup: string;
  text: string;
  textMuted: string;
  textDim: string;
  accent: string;
  accentFill: string;
  selection: string;
  error: string;
  warning: string;
  git: readonly [string, string, string, string, string];
}

/** Winc's four themes at the pinned revision (crates/winc-app/src/theme/winc.rs). */
export const WINC_THEMES: Record<WincThemeId, WincPaletteSource> = {
  "winc-daylight": {
    id: "winc-daylight",
    dark: false,
    frame: "#E9EBEF",
    card: "#FBFBFC",
    popup: "#FFFFFF",
    text: "#24272E",
    textMuted: "#5C6370",
    textDim: "#9AA0AB",
    accent: "#2B66D2",
    accentFill: "#2B66D2",
    selection: "#C9DCFA",
    error: "#C2373A",
    warning: "#9A6200",
    git: ["#2B66D2", "#16805F", "#C4432F", "#A43F98", "#16805F"],
  },
  "winc-rice-paper": {
    id: "winc-rice-paper",
    dark: false,
    frame: "#EAE6DE",
    card: "#F7F4EE",
    popup: "#FCFAF6",
    text: "#2A2824",
    textMuted: "#5F5A52",
    textDim: "#9C968C",
    accent: "#2A62C8",
    accentFill: "#2A62C8",
    selection: "#D6E0EE",
    error: "#BB3434",
    warning: "#935C00",
    git: ["#2A62C8", "#157A5A", "#BC402C", "#9D3B92", "#157A5A"],
  },
  "winc-night-flight": {
    id: "winc-night-flight",
    dark: true,
    frame: "#15171C",
    card: "#1B1E24",
    popup: "#23272E",
    text: "#D4D8DF",
    textMuted: "#959CA8",
    textDim: "#656C78",
    accent: "#78AEF2",
    accentFill: "#3D6FC4",
    selection: "#2C4468",
    error: "#F07F7F",
    warning: "#E2BA6A",
    git: ["#72A7EC", "#5FBFA0", "#EB7F6C", "#D898E0", "#5FBFA0"],
  },
  "winc-distant-hills": {
    id: "winc-distant-hills",
    dark: true,
    frame: "#1E2127",
    card: "#252930",
    popup: "#2C3038",
    text: "#CED3DB",
    textMuted: "#99A0AC",
    textDim: "#6C7380",
    accent: "#7DB2F2",
    accentFill: "#4472C2",
    selection: "#35496B",
    error: "#F08585",
    warning: "#E2BD70",
    git: ["#78ABEC", "#66C2A5", "#EC8573", "#DA9DE2", "#66C2A5"],
  },
};

/** Shared non-color tokens: Winc's type, radii and region geometry (theme.rs). */
export const SHARED_THEME_TOKENS: Record<string, string> = {
  radius: "8px",
  "radius-xs": "4px",
  "radius-control": "6px",
  "radius-tab": "8px",
  "radius-popup": "8px",
  "radius-bar": "10px",
  "radius-panel": "10px",
  "radius-floating": "12px",
  "radius-pill": "999px",
  "font-sans": "system-ui, sans-serif",
  "font-mono": "monospace",
  "text-xs": "10px",
  "text-xs--line-height": "14px",
  "text-sm": "12px",
  "text-sm--line-height": "18px",
  "text-base": "13px",
  "text-base--line-height": "20px",
  "text-lg": "15px",
  "text-lg--line-height": "22px",
  "text-xl": "18px",
  "text-xl--line-height": "26px",
  "text-2xl": "22px",
  "text-2xl--line-height": "30px",
  "frame-margin": "6px",
  "frame-gap": "6px",
  "frame-gap-half": "3px",
  "topbar-height": "40px",
  "status-height": "26px",
  "sidebar-header": "32px",
  "sidebar-default": "300px",
  "sidebar-min": "170px",
  "button-height": "28px",
  "button-small": "24px",
  "button-gap": "2px",
  "tab-height": "26px",
  "tab-gap": "4px",
  "tab-inset": "7px",
  "tab-width-max": "180px",
  "tree-row": "24px",
  "tree-indent": "16px",
  "sidebar-gap": "8px",
  "findbar-height": "36px",
  "switch-width": "32px",
  "switch-height": "18px",
};

type Rgb = [number, number, number];

function parse(hex: string): Rgb {
  const value = hex.replace("#", "");
  return [
    parseInt(value.slice(0, 2), 16),
    parseInt(value.slice(2, 4), 16),
    parseInt(value.slice(4, 6), 16),
  ];
}

function channel(value: number): string {
  return Math.round(Math.max(0, Math.min(255, value)))
    .toString(16)
    .padStart(2, "0")
    .toUpperCase();
}

function toHex([r, g, b]: Rgb): string {
  return `#${channel(r)}${channel(g)}${channel(b)}`;
}

/** Mix `foreground` over an opaque `background` by `t` (Winc's Palette::build mix). */
function mix(foreground: string, background: string, t: number): string {
  const [fr, fg, fb] = parse(foreground);
  const [br, bg, bb] = parse(background);
  return toHex([br + (fr - br) * t, bg + (fg - bg) * t, bb + (fb - bb) * t]);
}

function alpha(color: string, a: number): string {
  const [r, g, b] = parse(color);
  const rounded = Math.round(a * 1000) / 1000;
  return `rgba(${r}, ${g}, ${b}, ${rounded})`;
}

function fillStates(fill: string, textIsDark: boolean, source: WincPaletteSource): { hover: string; active: string } {
  const away = textIsDark ? "#FFFFFF" : source.dark ? source.frame : "#000000";
  return {
    hover: mix(away, fill, textIsDark ? 0.10 : 0.12),
    active: mix(away, fill, textIsDark ? 0.20 : 0.24),
  };
}

/** Builds every semantic token of one appearance from a Winc palette. */
export function buildPaletteTokens(source: WincPaletteSource): Record<string, string> {
  const ink = source.dark ? "#FFFFFF" : "#000000";
  const white = "#FFFFFF";
  const hover = alpha(ink, source.dark ? 0.05 : 0.045);
  const active = alpha(ink, source.dark ? 0.09 : 0.08);
  const group = mix(ink, source.card, source.dark ? 0.035 : 0.03);
  const border = mix(ink, source.card, source.dark ? 0.07 : 0.09);
  const input = mix(ink, source.card, source.dark ? 0.14 : 0.14);
  const selected = mix(source.accentFill, source.card, source.dark ? 0.32 : 0.16);
  const tabFill = mix(source.accentFill, source.card, source.dark ? 0.24 : 0.1);
  const tabEdge = mix(source.accentFill, source.card, source.dark ? 0.6 : 0.45);
  const primaryFgIsDark = source.dark;
  const primaryState = fillStates(source.accentFill, primaryFgIsDark, source);
  const destructiveFg = source.dark ? source.frame : white;
  const destructiveState = fillStates(source.error, source.dark, source);
  const successFg = source.dark ? source.frame : white;
  const successState = fillStates(source.git[1], source.dark, source);
  const warningFg = source.dark ? source.frame : white;
  const warningState = fillStates(source.warning, source.dark, source);
  const infoFg = source.dark ? source.frame : white;
  const infoState = fillStates(source.accent, source.dark, source);
  const popupTint = source.dark ? 0.62 : 0.72;
  const popupTintStrong = source.dark ? 0.78 : 0.84;
  const solidTint = 0.94;
  const solidTintStrong = 0.98;

  return {
    background: source.frame,
    foreground: source.text,
    card: source.card,
    "card-foreground": source.text,
    popover: source.popup,
    "popover-foreground": source.text,
    primary: source.accent,
    "primary-foreground": white,
    "primary-fill": source.accentFill,
    "primary-hover": primaryState.hover,
    "primary-active": primaryState.active,
    secondary: group,
    "secondary-foreground": source.text,
    "secondary-hover": mix(ink, source.card, source.dark ? 0.06 : 0.055),
    "secondary-active": mix(ink, source.card, source.dark ? 0.09 : 0.08),
    hover,
    active,
    muted: group,
    "muted-foreground": source.textMuted,
    "dim-foreground": source.textDim,
    accent: selected,
    "accent-foreground": source.text,
    selection: source.selection,
    "tab-fill": tabFill,
    "tab-edge": tabEdge,
    destructive: source.error,
    "destructive-foreground": destructiveFg,
    "destructive-hover": destructiveState.hover,
    "destructive-active": destructiveState.active,
    border,
    input,
    ring: source.accent,
    success: source.git[1],
    "success-foreground": successFg,
    "success-hover": successState.hover,
    "success-active": successState.active,
    warning: source.warning,
    "warning-foreground": warningFg,
    "warning-hover": warningState.hover,
    "warning-active": warningState.active,
    info: source.accent,
    "info-foreground": infoFg,
    "info-hover": infoState.hover,
    "info-active": infoState.active,
    "chart-1": source.accent,
    "chart-2": source.git[1],
    "chart-3": source.warning,
    "chart-4": source.error,
    "chart-5": source.git[3],
    sidebar: source.card,
    "sidebar-foreground": source.text,
    "sidebar-primary": source.accentFill,
    "sidebar-primary-foreground": white,
    "sidebar-accent": selected,
    "sidebar-accent-foreground": source.text,
    "sidebar-border": border,
    "sidebar-ring": source.accent,
    "glass-tint": alpha(source.popup, popupTint),
    "glass-tint-strong": alpha(source.popup, popupTintStrong),
    "glass-tint-solid": alpha(source.popup, solidTint),
    "glass-tint-strong-solid": alpha(source.popup, solidTintStrong),
    "glass-tint-solid-hover": alpha(mix(ink, source.popup, source.dark ? 0.06 : 0.045), 0.96),
    "glass-tint-solid-active": alpha(mix(ink, source.popup, source.dark ? 0.1 : 0.08), 0.98),
    "glass-edge": alpha(ink, source.dark ? 0.1 : 0.1),
    "glass-rim": alpha(white, source.dark ? 0.1 : 0.65),
    "glass-shadow": alpha("#000000", source.dark ? 0.5 : 0.14),
    "glass-wash": alpha(ink, source.dark ? 0.06 : 0.045),
    "glass-wash-strong": alpha(ink, source.dark ? 0.12 : 0.08),
    "glass-wash-selected": alpha(source.accentFill, source.dark ? 0.3 : 0.14),
    "overlay-scrim": alpha("#000000", source.dark ? 0.5 : 0.3),
  };
}

/** The full theme object NSH's `setTheme` takes for one Winc theme. */
export function buildWincTheme(id: WincThemeId): Theme {
  const tokens = buildPaletteTokens(WINC_THEMES[id]);
  return {
    cssVars: {
      theme: SHARED_THEME_TOKENS,
      light: tokens,
      dark: tokens,
    },
  };
}

/** "Follow system": Winc Daylight in light, Winc Night Flight in dark. */
export function buildSystemTheme(): Theme {
  return {
    cssVars: {
      theme: SHARED_THEME_TOKENS,
      light: buildPaletteTokens(WINC_THEMES["winc-daylight"]),
      dark: buildPaletteTokens(WINC_THEMES["winc-night-flight"]),
    },
  };
}

/** The app's own theme.json: Winc Daylight in light, Winc Night Flight in dark. */
export function buildDefaultThemeJson(): Theme {
  return buildSystemTheme();
}
