#!/bin/sh
set -eu

fail() { echo "Nibloom: $*" >&2; exit 1; }
[ "$(uname -s):$(uname -m)" = Linux:x86_64 ] || fail 'This installer requires Linux x86-64.'
bin=$HOME/.local/bin
root=$HOME/.local/opt/nibloom
apps=${XDG_DATA_HOME:-$HOME/.local/share}/applications
link=$bin/nibloom
if [ -e "$link" ] || [ -L "$link" ]; then
    [ "$(readlink "$link")" = "$root/current/nibloom" ] || fail "$link already exists."
fi

mkdir -p "$root" "$bin" "$apps"
tmp=$(mktemp -d "$root/.install.XXXXXX")
trap 'rm -rf "$tmp"' EXIT
fetch() { curl --proto '=https' --tlsv1.2 -fsSL "$1" -o "$2"; }
base=https://github.com/4fuu/nibloom/releases
fetch "$base/latest/download/SHA256SUMS" "$tmp/SHA256SUMS"
asset=$(awk '$2 ~ /^nibloom-v[0-9]+\.[0-9]+\.[0-9]+-linux-x64\.tar\.gz$/ || $2 == "winc-nsh-v2026.1219.0-linux-x64.tar.gz" {print $2}' "$tmp/SHA256SUMS")
[ "$(printf '%s\n' "$asset" | grep -c .)" = 1 ] || fail 'Expected one Linux archive.'
tag=v${asset#*-v}
tag=${tag%-linux-x64.tar.gz}
fetch "$base/download/$tag/$asset" "$tmp/$asset"
expected=$(awk -v file="$asset" '$2 == file {print $1}' "$tmp/SHA256SUMS")
actual=$(sha256sum "$tmp/$asset")
[ "${actual%% *}" = "$expected" ] || fail 'Checksum mismatch.'
tar -xzf "$tmp/$asset" -C "$tmp"
bundle=$tmp/${asset%.tar.gz}
helper=nibloom-pty
if [ "$asset" = winc-nsh-v2026.1219.0-linux-x64.tar.gz ]; then
    mv "$bundle/winc-nsh" "$bundle/nibloom"
    helper=winc-pty
fi
for exe in nibloom "$helper"; do
    [ -x "$bundle/$exe" ] || fail "Missing $exe."
done
if ldd "$bundle/nibloom" | grep 'not found'; then
    fail 'Install the missing libraries (GTK 4.14 or newer is required).'
fi

if [ ! -d "$root/$tag" ]; then
    mv "$bundle" "$root/$tag"
fi
ln -s "$tag" "$tmp/current"
mv -Tf "$tmp/current" "$root/current"
ln -sfnT "$root/current/nibloom" "$link"
icon=$root/current/nsh/assets/icon.svg
if [ ! -f "$icon" ]; then
    icon=accessories-text-editor
fi
cat > "$apps/dev.nibloom.app.desktop" <<EOF
[Desktop Entry]
Type=Application
Name=Nibloom
Exec="$link" %F
Icon=$icon
Categories=Development;TextEditor;
Terminal=false
EOF
echo "Installed Nibloom $tag. Open it from the applications menu or run $link."
