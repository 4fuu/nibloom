import { platform, token, type ViewStyle } from "nsh";
import { motion } from "./motion";

export const GLASS_BLUR = "blur(24px) saturate(160%)";
export const GLASS_MATERIAL = "regular";
export const GLASS_MATERIAL_INTERACTIVE = "regular interactive";

export type GlassVariant = "surface" | "overlay" | "interactive";
export type GlassRadius = "panel" | "floating" | "pill";

const radiusClass: Record<GlassRadius, string> = {
  panel: "rounded-(--radius-panel)",
  floating: "rounded-(--radius-floating)",
  pill: "rounded-(--radius-pill)",
};

const tintClass: Record<GlassVariant, string> = {
  surface: "bg-glass-tint",
  overlay: "bg-glass-tint-strong",
  interactive: "bg-glass-tint hover:bg-glass-wash active:bg-glass-wash-strong",
};

// Linux GTK draws no backdrop filter in NSH 0.10, so a bare translucent tint
// would leave text ghosting over moving content. Use the denser tint tokens
// there; macOS, iOS, Android, Windows and web keep the restrained tint and
// their material/blur.
const opaqueTintClass: Record<GlassVariant, string> = {
  surface: "bg-glass-tint-solid",
  overlay: "bg-glass-tint-strong-solid",
  interactive:
    "bg-glass-tint-solid hover:bg-glass-tint-solid-hover active:bg-glass-tint-solid-active",
};

/** Class names for one glass surface: tint, hairline edge, radius and state washes. */
export function glassClass(variant: GlassVariant = "surface", radius: GlassRadius = "floating"): string {
  const interactive = variant === "interactive" ? `${motion.fast} ${motion.press}` : "";
  const tint = platform.os === "linux" ? opaqueTintClass[variant] : tintClass[variant];
  return `border border-glass-edge ${radiusClass[radius]} ${tint} ${interactive}`;
}

/** The native glass material, blur fallback and token-driven shadow. */
export function glassStyle(variant: GlassVariant = "surface"): ViewStyle {
  const effect = variant === "interactive" ? GLASS_MATERIAL_INTERACTIVE : GLASS_MATERIAL;
  return {
    borderCurve: "continuous",
    glassEffect: effect,
    backdropFilter: GLASS_BLUR,
    boxShadow: `0 8px 24px ${token("glass-shadow")}, inset 0 1px 0 ${token("glass-rim")}`,
  };
}

export const glassPopupMotion = motion.panel;

export function glassPopupClass(radius: GlassRadius = "floating"): string {
  return `${glassClass("overlay", radius)} ${glassPopupMotion} p-1`;
}

export function glassPopupStyle(): ViewStyle {
  return glassStyle("overlay");
}
