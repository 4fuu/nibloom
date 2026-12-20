<img src="assets/icon.svg" width="96" alt="">

# Nibloom

Nibloom is a Rust code editor for Windows, macOS and Linux. It runs on [Native Shell](https://github.com/longbridge/nsh) and keeps Winc’s layout, themes and editing behavior, with Kubai line icons and bundled fonts for English and Chinese.

Upgrading from Winc on NSH? Nibloom keeps its own settings and session data. Existing `.winc` project files and plugin manifests remain compatible. See the [latest release](https://github.com/4fuu/nibloom/releases/latest) for downloads and release notes.

## Install

### macOS (Apple silicon)

```sh
brew tap 4fuu/nibloom https://github.com/4fuu/nibloom
brew install --cask 4fuu/nibloom/nibloom
```

Open **Nibloom** in Applications. The app is ad hoc signed and not notarized, so Gatekeeper may block the first launch. Native file dialogs currently report cancellation. Update with `brew upgrade --cask nibloom` or remove with `brew uninstall --cask nibloom`.

### Windows (x64)

With [Scoop](https://scoop.sh) and Git installed, run in PowerShell:

```powershell
scoop bucket add nibloom https://github.com/4fuu/nibloom
scoop install nibloom/nibloom
```

Open **Nibloom** from Start. The executable is unsigned. Update with `scoop update nibloom` or remove with `scoop uninstall nibloom`.

### Linux (x86-64)

On Ubuntu 24.04 or a compatible system with GTK 4.14+, curl, tar and sha256sum, run the [installer](scripts/install.sh) as your regular user:

```sh
curl --proto '=https' --tlsv1.2 -fsSL https://raw.githubusercontent.com/4fuu/nibloom/main/scripts/install.sh | sh
```

Open **Nibloom** from the applications menu or run `~/.local/bin/nibloom`. Rerun the command to upgrade. To uninstall, remove `~/.local/bin/nibloom`, `~/.local/opt/nibloom` and `${XDG_DATA_HOME:-$HOME/.local/share}/applications/dev.nibloom.app.desktop`.

## Updates

Nibloom checks GitHub Releases at launch. You can turn off automatic checks in Settings → About.

- If you use Scoop, Nibloom only notifies you when a newer version is available. Run `scoop update nibloom` to install it. Nibloom never runs Scoop or downloads the update itself.
- For Homebrew, the Linux installer and standalone builds, turn on **Install Updates Automatically** in Settings → About to let NSH download and verify updates in the background and install them when you quit. This is off by default on new installs. Turning it off affects future checks and does not cancel an update already scheduled for installation.

**Keep standalone builds in a dedicated directory.** The updater replaces that directory. If you installed `winc-nsh`, install `nibloom` separately, and save open work before switching. Rerunning the Linux installer still upgrades it.

## Choose fonts and language

Open Settings with the gear in the bottom-right corner. General offers Simplified Chinese, Traditional Chinese and English. Choose interface fonts under Appearance and code fonts under Editor. Each accepts family names or font paths in fallback order. Terminal follows the editor unless you select a separate font.

**System Default** restores the bundled fonts: Inter Variable and Noto Sans SC for the interface, Maple Mono CN for code, and Maple Mono NF CN for the terminal. No system installation is required.

## Run from source

Use stable Rust, Git and Python 3.11+. Linux also needs GTK 4 development headers, Clang and pkg-config. Run from the repository root:

```sh
python3 scripts/prepare.py
cargo build --locked -p nibloom -p winc-pty --bins
cargo run --locked -- README.md
```

Nibloom opens this file in an editor tab. The preparation script regenerates `.upstream` from the revision pinned in `Cargo.toml` and applies the branding patch. Rerun it after changes to the pin, patch, icons or package version. Keep edits outside `.upstream`.

```sh
cargo check --workspace --all-targets --locked
cargo test --workspace --locked
```

The [platform notes](PLATFORM.md) cover the event loop, input methods and macOS limitations. Always on Top and dragging files out of the editor are unavailable. Windows does not support dropping files into the editor. See [Releasing Nibloom](RELEASING.md) for packaging and release checks.

## License

Nibloom and Winc use [GPL-3.0-or-later](LICENSE). See [NOTICE](NOTICE) for third-party attribution, including Native Shell, [Kubai Icons](https://github.com/kubai087/kubai-icons) and the [bundled fonts](assets/fonts/README.md).

## Acknowledgments

Thank you to Chenyme, DEEIX AI and everyone who contributes to [Winc](https://github.com/DEEIX-AI/Winc). Their work on the editor, layout, themes and developer tools is the foundation of Nibloom.
