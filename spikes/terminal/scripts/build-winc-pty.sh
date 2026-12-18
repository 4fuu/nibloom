#!/usr/bin/env bash
# Builds Winc's terminal helper at the pinned revision and puts it where
# debug builds of terminal-native look for it (ext/terminal-native/target/winc-pty).
set -euo pipefail

rev="d779128b9d745aabc2c32b44199c4da6ad7d21d8"
spike="$(cd "$(dirname "$0")/.." && pwd)"
crate="$spike/ext/terminal-native"
src="$crate/target/winc-pty-src"
out="$crate/target/winc-pty"

export PATH="$HOME/.local/bin:$HOME/.cargo/bin:$PATH"
mkdir -p "$crate/target"

if [ ! -d "$src/.git" ]; then
  mkdir -p "$src"
  git -C "$src" init -q
  git -C "$src" remote add origin https://github.com/DEEIX-AI/Winc
fi
git -C "$src" fetch -q --depth 1 origin "$rev"
git -C "$src" checkout -q FETCH_HEAD
cargo build --manifest-path "$src/Cargo.toml" --release --package winc-pty --bin winc-pty
cp "$src/target/release/winc-pty" "$out"
chmod +x "$out"
# Also place the helper in the crate's assets so `nsh package` ships it under
# nsh/assets/@terminal-native/winc-pty (the file is gitignored).
mkdir -p "$crate/assets"
cp "$src/target/release/winc-pty" "$crate/assets/winc-pty"
chmod +x "$crate/assets/winc-pty"
printf '%s\n' "$out"
