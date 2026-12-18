# Design

The editor is a work surface: code and text are the content; everything else
floats over it in Liquid Glass.

## Principles

1. **Content is the ground.** The editor area is opaque and calm. Glass is for
   what floats above it, never for the text being edited.
2. **Glass is deliberate.** A surface is glass when content scrolls beneath it
   and the reader benefits from seeing that: the sidebar, the tab strip, the
   status bar, the terminal panel, the command palette, dialogs, popovers,
   menus, hover cards. Settings lists and the editor gutter are solid.
3. **One material.** Every glass surface uses the same material
   (`glassEffect: "regular"`, `backdropFilter: "blur(24px) saturate(160%)"`),
   the same corner radii and the same tint rules. A control that floats over
   glass is glass itself; a control on a solid surface is solid.
4. **Legible over anything.** Text on glass keeps contrast over light and dark
   content moving behind it: a restrained translucent tint under the text, never
   an opaque fill that would hide the material.
5. **Dark and light, both.** Every token has a light and a dark value. The
   editor follows the app's theme, and the terminal has its own.

## Tokens

Semantic tokens only, defined once in the theme and consumed by name
(`bg-background`, `text-foreground`, `text-muted-foreground`, `border-border`,
`bg-primary`, `text-primary-foreground`, `bg-accent`, `bg-destructive`, and so
on). No hex values, RGBA or palette classes in feature code. A missing role is
added to the theme first.

Glass tokens: the material, the tint over it in light and dark, the hairline
edge, and the shadow under a floating surface.

## Surfaces

| Surface | Material | Notes |
| --- | --- | --- |
| Editor area | Solid | The ground; no blur |
| Sidebar (file tree, Git, search results) | Glass | Floats over the editor with a margin |
| Tab strip | Glass | Floats over the editor's top edge |
| Status bar | Glass | Floats over the editor's bottom edge |
| Bottom panel (terminal, problems, output) | Glass | Floats over the editor |
| Command palette, quick open | Glass, in a window of its own | Centered, with a dimmed backdrop |
| Dialogs, popovers, menus, hover cards, tooltips | Glass | Own their edge; no extra border |
| Settings, start page | Solid | Dense reading, no content behind |
| Preview (Markdown, image, PDF) | Solid | The preview is the content |

## Geometry

- A 4-point spacing grid. Control heights: 28 (compact), 32 (regular), 36
  (large). Icon buttons are square at the control height.
- Radii: 8 for controls inside a surface, 12 for panels and cards, 16 for
  floating panels, 18 for pills. One radius per level; no mixing within a row.
- The window margin around floating panels is 12; the gap between panels is 8.
- Icons are Kubai line icons at 16 points inside 28 and 32 controls, at 20
  inside 36. They take the text color of their place.

## Type

- Interface text: the system font at 13, with 11 for secondary labels and 12
  for dense rows.
- Code: the theme's monospaced font at 13 with a 20-point row, in the editor and
  the terminal.
- One weight per level: regular for content, medium for the active item, semibold
  for titles.

## Motion

- Durations: 120 ms for hover and press feedback, 180 ms for panels and
  popovers, 240 ms for dialogs and window-level changes.
- Easing: the platform's default ease-out for entrances, ease-in for exits; a
  spring only for the selection indicator and the command palette.
- Every state change is animated: a panel slides and fades from its edge, a
  popover grows from its trigger, the active tab indicator slides, a pressed
  control scales to 0.97, a hover adds a wash.
- Reduced motion turns all of it into a short fade.

## Interaction states

Every interactive element has: rest, hover (a wash), pressed (a stronger wash
and a slight scale), focus-visible (a ring in the primary color, never removed),
disabled (reduced opacity, no press), and selected (the accent wash).
Glass controls that are interactive use the `interactive` material so the glass
itself responds to the pointer.

## Accessibility

- Every action is reachable by keyboard, in a visible focus order.
- Every control has a role and a name; icon-only buttons carry an
  accessibility label and a tooltip.
- Text on glass and on solid surfaces meets 4.5:1 contrast in both themes.
