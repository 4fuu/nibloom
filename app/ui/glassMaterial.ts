import { platform, token, type ViewStyle } from "nsh";
import { motion } from "./motion";

export const GLASS_BLUR_VALUE = "blur(24px) saturate(160%)";
export const GLASS_BASE_MATERIAL = "regular";
export const GLASS_INTERACTIVE_MATERIAL = "regular interactive";

export type GlassKind = "surface" | "overlay" | "interactive";
export type GlassCorner = "panel" | "floating" | "popup" | "bar" | "pill" | "control";

const radiusClass: Record<GlassCorner, string> = {
  panel: "rounded-(--radius-panel)",
  floating: "rounded-(--radius-floating)",
  popup: "rounded-(--radius-popup)",
  bar: "rounded-(--radius-bar)",
  pill: "rounded-(--radius-pill)",
  control: "rounded-(--radius-control)",
};

const tintClass: Record<GlassKind, string> = {
  surface: "bg-glass-tint",
  overlay: "bg-glass-tint-strong",
  interactive: "bg-glass-tint hover:bg-glass-wash active:bg-glass-wash-strong",
};

// Linux GTK draws no backdrop filter in NSH 0.10, so a bare translucent tint
// would leave text ghosting over moving content. Use the dense tint tokens
// there; macOS, iOS, Android, Windows and web keep the restrained tint and
// their material/blur.
const opaqueTintClass: Record<GlassKind, string> = {
  surface: "bg-glass-tint-solid",
  overlay: "bg-glass-tint-strong-solid",
  interactive:
    "bg-glass-tint-solid hover:bg-glass-tint-solid-hover active:bg-glass-tint-solid-active",
};

/** Class names for one glass surface: tint, hairline edge, radius and state washes. */
export function glassClass(variant: GlassKind = "surface", corner: GlassCorner = "floating"): string {
  const interactive = variant === "interactive" ? `${motion.fast} ${motion.press}` : "";
  const tint = platform.os === "linux" ? opaqueTintClass[variant] : tintClass[variant];
  return `border border-glass-edge ${radiusClass[corner]} ${tint} ${interactive}`;
}

/** The native glass material, blur fallback and token-driven shadow. */
export function glassStyle(variant: GlassKind = "surface"): ViewStyle {
  const effect = variant === "interactive" ? GLASS_INTERACTIVE_MATERIAL : GLASS_BASE_MATERIAL;
  return {
    borderCurve: "continuous",
    glassEffect: effect,
    backdropFilter: GLASS_BLUR_VALUE,
    boxShadow: `0 8px 24px ${token("glass-shadow")}, inset 0 1px 0 ${token("glass-rim")}`,
  };
}

export const glassPopupMotion = motion.panel;

export function glassPopupClass(corner: GlassCorner = "popup"): string {
  return `${glassClass("overlay", corner)} ${glassPopupMotion} p-1`;
}

export function glassPopupStyle(): ViewStyle {
  return glassStyle("overlay");
}
