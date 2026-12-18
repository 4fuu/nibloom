# Winc on NSH

Winc's own code, unmodified, running on NSH (Native Shell) instead of winit and
CPUI's renderer. The repository's original TSX app stays in `app/` until this
port replaces it; `nsh` commands run from `port/` act on the port.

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

## Running

```sh
cd port
cargo run            # Linux: builds the GTK-backed app
cargo check -p winit # one shim
```

`nsh run` also works once the `nsh` CLI's runner versions match the crates.

## Reference

- Winc source: <https://github.com/DEEIX-AI/Winc> at the pinned revision.
- Reference build: `Winc-0.3.798-linux-x64.AppImage` from its releases, run
  under Xvfb; its screenshot is the visual oracle for the port.

## Licensing

Winc is GPL-3.0-or-later; this repository is too, because the port links it.
NSH is Apache-2.0, `cpui-render` and `cpui-icons` are Apache-2.0, and the Kubai
icon data is MIT (`licenses/LICENSE-KUBAI-ICONS`). Shim code is written for
this project; anything copied from those crates keeps its notice in `NOTICE`.
