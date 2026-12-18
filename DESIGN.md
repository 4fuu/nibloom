# Design

The layout follows Winc: two cards on a window frame, a sidebar and an editor,
with a status bar across the bottom. Glass is for what floats over them, not
for the cards.

## Principles

1. **Winc's layout and density.** The geometry below is Winc's, taken from
   `crates/winc-app/src/theme.rs` and `crates/winc-app/src/layout.rs` at the
   pinned revision. Do not restyle it for its own sake.
2. **The cards are solid.** The sidebar card and the editor card are opaque,
   as in Winc. The code being edited is never drawn on glass.
3. **Glass is for floating surfaces.** Command palette, quick open, dialogs,
   menus, popovers, tooltips, the find bar, settings: anything that appears
   over the cards and can be dismissed. Nothing else is glass.
4. **One material.** Every glass surface uses the same material
   (`glassEffect: "regular"`, `backdropFilter: "blur(24px) saturate(160%)"`),
   the same radius and the same tint rules.
5. **Legible everywhere.** Text on glass keeps its contrast over light and
   dark content: a restrained translucent tint under it, never an opaque fill
   that hides the material. Where the platform draws no blur (Linux GTK in
   NSH 0.10.0), use the dense tint tokens.
6. **Winc's colours.** The four Winc themes, in Winc's values. Every token
   has a light and a dark value; the terminal has its own palette.

## Layout

Logical pixels, origin at the window's top left. Two cards sit on the window
frame with a margin around and between them; the status bar spans the window
bottom, below the cards.

| Measure | Value |
| --- | --- |
| Frame margin (window edge to a card) | 6 |
| Gap between the sidebar card and the editor card | 6 |
| Top bar (traffic lights, sidebar toggle, tabs), at the top of both cards | 40 |
| Sidebar second row (project, branch, view tools) | 32 |
| Status bar height | 26 |
| Sidebar default width | 300 |
| Sidebar minimum width | 170 |

- The sidebar card runs from the frame margin at the top to the status bar at
  the bottom; its bottom edge touches the status bar with no gap.
- The editor card starts after the gap and runs to the right frame margin. Its
  top bar holds the tabs; the editor area starts at y = 46 (6 + 40).
- The sidebar toggle button sits at the left of the top bar, after the window
  controls, and does not move when the sidebar opens or closes.
- The tab strip fills the top bar from the toggle to its right edge.
- The terminal panel slides out of the editor card, from its bottom or its
  right side, with a draggable divider between them.
- The find bar floats at the editor's top right corner, 8 from the top and
  right edges.

## Density

| Measure | Value |
| --- | --- |
| Button (top bar, tab strip) | 28 |
| Small button (toolbars, find bar, list rows) | 24 |
| Gap between adjacent buttons | 2 |
| Tab height | 26 |
| Gap between tabs | 4 |
| Inset of the first tab from the tab strip's left edge | 7 |
| Tab width | 80 to 180, fitting the file name |
| Tree row height | 24 |
| Tree indent per level | 16 |
| Sidebar gap between stacked blocks | 8 |
| Find bar, go-to-line bar height | 36 |

## Radii

| Element | Radius |
| --- | --- |
| Cards (sidebar, editor, terminal panel) | 10 |
| Floating cards (settings) | 12 |
| Floating bars (find bar, go-to-line) | 10 |
| Popups (menus, tooltips, change cards) | 8 |
| Tabs | 8 |
| Rows and buttons | 6 |
| Text selection | 4 |

## Type

- Interface text: the system font at 13; secondary text (paths, hints,
  shortcuts) at 12; project badge initials at 10.
- Code: the monospaced font at 12 with a line height of 18 (ratio 20/13),
  in the editor and the terminal.
- One weight per level: regular for content, medium for the active item,
  semibold for titles.

## Themes

Winc's four themes, by Winc's names and values. Each defines the window
frame, the card, the popup, text, muted text, dim text, accent, accent fill,
selection, error and warning.

| Theme | Mode | Frame | Card | Popup | Text | Muted | Dim | Accent | Accent fill | Selection | Error | Warning |
| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |
| Winc Daylight | light | #E9EBEF | #FBFBFC | #FFFFFF | #24272E | #5C6370 | #9AA0AB | #2B66D2 | #2B66D2 | #C9DCFA | #C2373A | #9A6200 |
| Winc Rice Paper | light | #EAE6DE | #F7F4EE | #FCFAF6 | #2A2824 | #5F5A52 | #9C968C | #2A62C8 | #2A62C8 | #D6E0EE | #BB3434 | #935C00 |
| Winc Night Flight | dark | #15171C | #1B1E24 | #23272E | #D4D8DF | #959CA8 | #656C78 | #78AEF2 | #3D6FC4 | #2C4468 | #F07F7F | #E2BA6A |
| Winc Distant Hills | dark | #1E2127 | #252930 | #2C3038 | #CED3DB | #99A0AC | #6C7380 | #7DB2F2 | #4472C2 | #35496B | #F08585 | #E2BD70 |

In Winc the sidebar card and the editor card share one colour. A dark theme's
accent fill is darker than its accent, because the accent is for lines, icons
and text and the fill is for whole blocks.

## Tokens

Semantic tokens only, defined once in the theme and consumed by name
(`bg-background`, `text-foreground`, `text-muted-foreground`, `border-border`,
`bg-primary`, `text-primary-foreground`, `bg-accent`, `bg-destructive`, and so
on). No hex values, RGBA or palette classes in feature code. A missing role is
added to the theme first.

Glass tokens: the material, the tint over it in light and dark, the hairline
edge, and the shadow under a floating surface.

## Surfaces

| Surface | Material |
| --- | --- |
| Window frame, sidebar card, editor card, status bar | Solid |
| Terminal panel, Git panel | Solid; they are part of the editor card |
| Editor gutter, minimap, scrollbars | Solid |
| Command palette, quick open | Glass, over a scrim |
| Dialogs, settings | Glass, over a scrim |
| Menus, context menus, popovers, tooltips, hover cards | Glass |
| Find bar, go-to-line bar | Glass |
| Preview (Markdown, image, PDF) | Solid; the preview is the content |

## Motion

- Durations: 120 ms for hover and press feedback, 180 ms for panels and
  popovers, 240 ms for dialogs and window-level changes.
- Easing: the platform's default ease-out for entrances, ease-in for exits; a
  spring only for the selection indicator and the command palette.
- Every state change is animated: a panel slides and fades from its edge, a
  popover grows from its trigger, the active tab indicator slides, a pressed
  control scales to 0.97, a hover adds a wash.
- Reduced motion turns all of it off: transitions are instant and press
  scaling is disabled.

## Interaction states

Every interactive element has: rest, hover (a wash), pressed (a stronger wash
and a slight scale), focus-visible (a ring in the accent colour, drawn on the
control itself so a rounded container never clips it), disabled (reduced
opacity, no press), and selected (the accent wash).

## Accessibility

- Every action is reachable by keyboard, in a visible focus order.
- Every control has a role and a name; icon-only buttons carry an
  accessibility label and a tooltip.
- Text meets 4.5:1 contrast in every theme.
