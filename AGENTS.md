# Repository guide

This is an NSH app: the UI in TSX, the engine in Rust nshm crates under `ext/`.
Read `.agents/skills/nsh/SKILL.md` before writing code, and the guides it names
(`.agents/skills/nsh/references/`, `.agents/skills/nsh-design-guides/`). They
are the rules; this file only records what is specific to this project.

## Versions

- nsh 0.10.0, crates `nsh-core` and `nsh-base` at `0.10.0`.
- Winc at revision `d779128b9d745aabc2c32b44199c4da6ad7d21d8`, as git
  dependencies. Never use the `dev` branch tip.
- Kubai Icons at revision `bf69105c8856fa7157192b088a6c6410e08fb282`.

## Commands

Run from the repository root:

```shell
nsh check     # the only type check
nsh test      # cargo test of ext/, then *.test.tsx, headless
nsh run       # the GTK window, with hot reload
```

A cold Rust build takes about nine minutes; a warm one takes seconds. Never
kill a build that is under ten minutes old.

To look at the UI, run it under Xvfb and capture the window:

```shell
scripts/shot.sh <name> [WxH]
```

Screenshots go to `.amp/in/artifacts/`. Inspect them with `view_media`; a test
that passes says nothing about how a screen looks.

## Where things live

- `app/` is the root app: its entry is `app/App.tsx`, and `nsh` commands run
  from the repository root act on it. `nsh test` looks for tests in `app/`
  only.
- `app/ui/` is the design system: theme tokens, glass surfaces, `Icon`, the
  styled controls. Features compose these; they do not style controls
  themselves and do not import `nsh/base` controls directly.
- `app/shell/` is the shell: window, layout, command registry, panel registry,
  settings service, module registration, translations.
- `app/features/<area>/` holds one feature area. Each area registers itself
  through its own entry module; nothing else imports its internals.
- `ext/<area>-native/` holds that area's Rust: one nshm crate per directory,
  listed in the app's `nsh.json` under `dependencies`. Only crates listed
  there are exported to TSX; crates share code with path dependencies.
- `spikes/<name>/` is a self-contained NSH app with its own `nsh.json` for
  proving one technical question. Build and test it from its own directory;
  the root app never imports it.
- `assets/icons/` holds the Kubai line icons. Regenerate with
  `scripts/export-icons.mjs`.

## Rules that apply everywhere

- Never invent an NSH API. Look it up in `.nsh/types` or the crate source.
- Components run once. Read signals in JSX or a closure.
- A debug build prints "a signal was written in an effect" for every
  `<Editor>` mount (three per editor, one more on a value replacement). It
  comes from `nsh-base` 0.10.0's own editor (`src/editor/controller.rs`), not
  from app code, and no app change removes it. Do not chase it.
- One owner per piece of state. A document's text, history and revision live
  in Rust, one per buffer; the TSX side holds views of it.
- All positions crossing the Rust and TSX boundary go through the conversion
  helpers in `ext/core-native`; Winc counts Unicode scalars and bytes, NSH
  counts UTF-16 units.
- An open document is owned by Rust: its text, history, revision and dirty
  state, one per buffer. NSH's `Editor` is a controlled view of it. No feature
  calls `EditorRef.setValue`, `edit`, `run("undo")`, `run("redo")`, `canUndo()`
  or `canRedo()` for document state, and every undo and redo key is bound with
  `overFocused: true` so it reaches the Rust service. The Editor's own history
  is dead weight and must never be reachable.
- Every long operation is cancellable and reports its result to the UI thread
  through the event bridge in `ext/core-native`; nothing polls.
- Colors come from theme tokens, never from hex values in feature code.
- Icons come from `app/ui/Icon`; never a text character or an emoji.

## Licensing

The project is GPL-3.0-or-later because it links Winc's crates. Keep
`LICENSE`, `NOTICE` and `licenses/` intact, and do not copy code from the
Kubai Icons skill or website (all rights reserved); only the exported icon
SVGs are used.
