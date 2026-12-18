# winc-nsh

Winc (fast Rust desktop editor) rebuilt on NSH, the Rust-first native UI framework from Longbridge.

## Layout

| Path | What it is |
| --- | --- |
| `app/` | The app's TSX: the entry `app/App.tsx`, the shell, the design system in `app/ui`, the features |
| `ext/` | The app's Rust: one nshm crate per area, each named in `nsh.json` |
| `spikes/` | Self-contained apps that prove one technical question each |
| `assets/icons/` | Kubai line icons as static SVG |
| `scripts/` | Tooling: the icon export, the Linux screenshot harness |
| `.agents/` | Orb setup and the NSH coding skills |

## Development

The orb setup script installs everything: nsh 0.10.0, Rust, GTK 4 and Xvfb.

```shell
nsh check          # cargo check of ext/, then tsc against the generated types
nsh test           # cargo test of ext/, then the *.test.tsx files, headless
nsh run            # the GTK window
nsh package --target linux
```

The first build of the Rust crates takes about nine minutes on four cores; later builds take seconds.

## License

GPL-3.0-or-later. See [NOTICE](NOTICE) for the third-party components.
