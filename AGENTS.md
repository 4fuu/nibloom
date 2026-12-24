# Repository guide

Read `.agents/skills/nsh/SKILL.md` and its Rust coding guides before writing code. Check NSH APIs against the resolved crate source. Follow the NSH design guides within Winc's existing visual style.

## Desktop app

Run Cargo from the repository root so `.cargo/config.toml` patches Winc's dependencies. Use `cargo run --locked` because `src/main.rs` registers Winc's event loop before NSH mounts `App`. Check with `cargo check --workspace --all-targets --locked` and `cargo test --workspace --locked`. On memory-constrained orbs use `-j 2`. Never kill a cold build under ten minutes old.

Inspect Linux rendering under Xvfb with `scripts/shot.sh <name> [file-or-directory]`. Screenshots go to `.amp/in/artifacts/`.

Keep the Winc revision in `Cargo.toml` pinned. Preserve upstream layout, themes, density and editor behavior. Adapt windows and input in `shims/winit`, drawing and text in `shims/cpui-render`, and Kubai line icons in `shims/cpui-icons`. Follow the icon crate's README to regenerate geometry. Keep AppKit calls on the main thread.

Keep Nibloom editor-only. Exclude Winc's code plugin runtime (DEEIX-AI/Winc#1664) from future upgrades and backports. Preserve compatibility with existing declarative manifests.

The experiments in `spikes/` are standalone. Build them from their own directories and keep them out of the desktop app.

Keep `LICENSE`, `NOTICE`, `licenses/` and the shim notices with the project. Only use MIT-licensed Kubai icon data, not code from its skill or website.

## Releases

- Follow [RELEASING.md](RELEASING.md) for each release. The agent handling the release writes the notes directly on the GitHub draft after checking its assets.
