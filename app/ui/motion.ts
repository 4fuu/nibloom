// Animation tokens beside the theme. Durations follow DESIGN.md: 120 ms for
// hover and press, 180 ms for panels and popovers, 240 ms for dialogs.
// Every transition includes motion-reduce:transition-none and press scales
// use motion-safe:, so reduced motion turns motion into a short fade.

export const durations = {
  fast: 120,
  panel: 180,
  overlay: 240,
  spring: { stiffness: 620, damping: 36 },
} as const;

export const easings = {
  enter: "cubic-bezier(0.22, 1, 0.36, 1)",
  exit: "cubic-bezier(0.4, 0, 1, 1)",
} as const;

export const scales = {
  press: 0.97,
  iconPress: 0.95,
} as const;

export const motion = {
  /** Hover, press and selection washes on buttons and rows. */
  fast: "transition-[background-color,border-color,color,opacity,transform] duration-[120ms] ease-out motion-reduce:transition-none",
  /** Floating panel and popup entrances. */
  panel: "transition-[opacity,transform] duration-[180ms] ease-out motion-reduce:transition-none",
  /** Dialogs and window-level surfaces. */
  overlay: "transition-[opacity,transform] duration-[240ms] ease-out motion-reduce:transition-none",
  /** Press scale on ordinary controls. */
  press: "motion-safe:active:scale-[0.97]",
  /** Press scale on icon-only controls. */
  iconPress: "motion-safe:active:scale-[0.95]",
  /** Popup entrance and exit classes for nsh/base popup hosts. */
  popupStarting: "opacity-0 motion-safe:scale-95",
  popupEnding: "opacity-0 motion-safe:scale-95",
  /** Skeleton/loading pulse that stops under reduced motion. */
  pulse: "animate-pulse motion-reduce:animate-none",
  /** Spinner rotation for busy controls; stops under reduced motion. */
  spin: "animate-spin motion-reduce:animate-none",
} as const;
