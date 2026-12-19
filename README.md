# Winc on NSH

[Winc](https://github.com/DEEIX-AI/Winc) runs on Native Shell (NSH) with its original editor, layout and themes. Kubai line icons replace the original icons. Linux and macOS have been tested; Windows remains unverified. See the [macOS limitations](#macos) before relying on native file dialogs.

## Install Winc on NSH

### macOS (Apple silicon)

Use [Homebrew](https://brew.sh). If you already have another `Winc.app` in Applications, move it aside first. The app is ad hoc signed and not notarized, so Gatekeeper may block the first launch.

```sh
brew tap 4fuu/winc-nsh https://github.com/4fuu/winc-nsh
brew install --cask 4fuu/winc-nsh/winc-nsh
```

Open **Winc** in Applications. Update with `brew upgrade --cask winc-nsh` or remove with `brew uninstall --cask winc-nsh`.

### Windows (x64)

With [Scoop](https://scoop.sh) and Git installed, run in PowerShell:

```powershell
scoop bucket add winc-nsh https://github.com/4fuu/winc-nsh
scoop install winc-nsh/winc-nsh
```

Open **Winc on NSH** from Start. The executable is unsigned. Update with `scoop update winc-nsh` or remove with `scoop uninstall winc-nsh`.

### Linux (x86-64)

On Ubuntu 24.04 or a compatible system with GTK 4.14+, curl, tar and sha256sum, run the [installer](scripts/install.sh) as your regular user:

```sh
curl --proto '=https' --tlsv1.2 -fsSL https://raw.githubusercontent.com/4fuu/winc-nsh/main/scripts/install.sh | sh
```

Open **Winc on NSH** from the applications menu or run `~/.local/bin/winc-nsh`. Rerun the command to upgrade. To uninstall, remove `~/.local/bin/winc-nsh`, `~/.local/opt/winc-nsh` and `${XDG_DATA_HOME:-$HOME/.local/share}/applications/dev.wincnsh.app.desktop`.

## Run from source

Use stable Rust with Cargo and Git. On Linux, install GTK 4 development headers, Clang and pkg-config. Run from the repository root so Cargo loads the local overrides in `.cargo/config.toml`:

```sh
cargo run --locked -- README.md
```

Winc opens this file in an editor tab. Run `cargo run --locked` without a path for a normal launch. The binary in `src/main.rs` starts Winc's event loop before NSH mounts the app.

```sh
cargo check --workspace --all-targets --locked
cargo test --workspace --locked
```

## Choose fonts and language

Open Settings with the gear in the bottom-right corner. General offers Simplified Chinese, Traditional Chinese and English. Choose interface fonts under Appearance and code fonts under Editor. Each accepts font family names or font file paths, in fallback order. Terminal follows the editor unless you select a separate font.

Winc tries your choices first. The **System Default** option restores the bundled fonts: Inter Variable and Noto Sans SC for the interface, Maple Mono CN for code, and Maple Mono NF CN for the terminal. No system installation is required. Include the [font licenses](assets/fonts/README.md) when distributing the executable.

## How it works

`winc-app` is a git dependency pinned to one Winc revision
(`d779128b9d745aabc2c32b44199c4da6ad7d21d8`). Nothing in Winc's source changes.
Instead `.cargo/config.toml` patches Winc's three platform crates with shims in
`shims/` that implement the same APIs on NSH:

| crate | what Winc uses it for | the shim |
| --- | --- | --- |
| `winit` 0.30 | event loop, windows, input, monitors, platform extensions | NSH windows, input and desktop APIs (`shims/winit`) |
| `cpui-render` 0.4 | layout, painting, text, offscreen rendering | NSH canvas (`Painter`), NSH text engine (`shims/cpui-render`) |
| `cpui-icons` 0.4 | icon geometry | Kubai line icons (`shims/cpui-icons`) |

So Winc's layout, colors, density and behavior are kept by construction: the
same code computes them. Only the icons come from a different set (Kubai line
icons), as the product direction asks.

## Threads

NSH runs the platform's main loop on the main thread and the app's Rust code on
an engine thread. Winc's `winc_app::run` sets up its state on the main thread
and calls `EventLoop::run_app`; the winit shim turns that into
`platform::run_app`, which keeps the main thread in NSH's loop. The app root
(`src/lib.rs`) spawns the pump task that drives Winc's `ApplicationHandler` on
the engine thread, where NSH text measurement and canvas drawing are
available. Events from NSH input handlers and from Winc's own background
threads reach the pump through channels; frames go the other way to the
window's canvas.

Winc's entry point marks the thread it runs on as the UI thread, which must
not wait for a remote host's reply (`winc_backend::remote::forbid_blocking`).
That flag is per thread, and here the UI thread is the engine thread, so the
app root (`src/lib.rs`) sets it there too. Without it, work on remote files
runs inline on the engine thread and the window stops responding until the
host answers.

## macOS

Winc's macOS code calls AppKit directly, and AppKit requires the main thread,
so on macOS Winc's handler, text measurement and canvas recording run there.
NSH's runtime, windows and presentation stay on the engine thread; the winit
shim passes bounded batches of events from the engine to the main thread, and
the cpui-render shim measures through NSH's own CoreText engine on the main
thread. Linux and Windows run Winc's handler on the engine thread.

On the first dispatch the winit shim reclasses NSH's application delegate as
`WinitApplicationDelegate` and removes NSH's default Edit and Window menus, so
that Winc's menu bar and quit handling attach. A generic app using this shim
gets the same treatment.

Known limitations:

- There is no raw window handle. Features that need the `NSWindow` or `NSView`
  (the native text-input hook, display link, native sheets, window tweaks) take
  Winc's fallback paths, and file dialogs report cancellation.
- Winc's hooks that run before `EventLoop::run_app` (Finder file-open,
  key-equivalent localization) do not find the app delegate yet.
- Extra windows are queued to the engine thread and have not been run on a Mac.
- Files cannot be dragged out of the window, the frame is not synchronized with
  the display link, and the accessibility selection is not exposed.

## Input method

Each window carries a transparent native input that receives the platform input
method's composition and committed text, delivered as `Ime::Preedit` and
`Ime::Commit`; it is focused only while Winc allows IME. While it is focused,
named keys and modified character keys are forwarded as synthetic key events
built from the US layout, with an immediate release and `repeat: false`, and
unmodified character keys arrive as `Ime::Commit`. A modified character that a
layout would type (AltGr, Option) is taken as a shortcut.

## Known limitations

- Window drag and resize work on Linux: the shim asks the window's GTK
  toplevel to start a native move or resize (`nsh_platform_linux::native_view`
  and the re-exported `gtk4`), which the window manager drives. Checked under
  bare Xvfb and under Openbox. The other platforms use a pointer-driven
  emulation of the same calls, which has not been run.
- The window icon is a no-op on every platform, because NSH 0.10 has no
  per-window icon: the taskbar and window show no Winc icon, and changing the
  icon in Settings has no visible effect.
- Always on Top is disabled, because Winc turns the toggle off when winit
  reports no window handle.
- Files cannot be dragged out of the window. Dragging a file in from another
  app does not work on Windows; on Linux the drop position falls back to the
  last pointer position seen inside the window.

Windows has not been run; its entries come from reading Winc's code.

## Reference

- Winc source: <https://github.com/DEEIX-AI/Winc> at the pinned revision.
- Reference build: `Winc-0.3.798-linux-x64.AppImage` from its releases, run
  under Xvfb; its screenshot is the visual oracle for the port.

## Licensing

Winc is GPL-3.0-or-later; this repository is too, because the port links it.
NSH is Apache-2.0, `cpui-render` and `cpui-icons` are Apache-2.0, and the Kubai
icon data is MIT (`licenses/LICENSE-KUBAI-ICONS`). Shim code is written for
this project; anything copied from those crates keeps its notice in `NOTICE`.
