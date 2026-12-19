#!/bin/sh
set -eu

fail() { echo "Winc on NSH: $*" >&2; exit 1; }
[ "$(uname -s):$(uname -m)" = Linux:x86_64 ] || fail 'This installer requires Linux x86-64.'
bin=$HOME/.local/bin
root=$HOME/.local/opt/winc-nsh
apps=${XDG_DATA_HOME:-$HOME/.local/share}/applications
link=$bin/winc-nsh
if [ -e "$link" ] || [ -L "$link" ]; then
    [ "$(readlink "$link")" = "$root/current/winc-nsh" ] || fail "$link already exists."
fi

mkdir -p "$root" "$bin" "$apps"
tmp=$(mktemp -d "$root/.install.XXXXXX")
trap 'rm -rf "$tmp"' EXIT
fetch() { curl --proto '=https' --tlsv1.2 -fsSL "$1" -o "$2"; }
base=https://github.com/4fuu/winc-nsh/releases
fetch "$base/latest/download/SHA256SUMS" "$tmp/SHA256SUMS"
asset=$(awk '$2 ~ /^winc-nsh-v[0-9]+\.[0-9]+\.[0-9]+-linux-x64\.tar\.gz$/ {print $2}' "$tmp/SHA256SUMS")
[ "$(printf '%s\n' "$asset" | grep -c .)" = 1 ] || fail 'Expected one Linux archive.'
tag=${asset#winc-nsh-}
tag=${tag%-linux-x64.tar.gz}
fetch "$base/download/$tag/$asset" "$tmp/$asset"
expected=$(awk -v file="$asset" '$2 == file {print $1}' "$tmp/SHA256SUMS")
actual=$(sha256sum "$tmp/$asset")
[ "${actual%% *}" = "$expected" ] || fail 'Checksum mismatch.'
tar -xzf "$tmp/$asset" -C "$tmp"
bundle=$tmp/${asset%.tar.gz}
for exe in winc-nsh winc-pty; do
    [ -x "$bundle/$exe" ] || fail "Missing $exe."
done
if ldd "$bundle/winc-nsh" | grep 'not found'; then
    fail 'Install the missing libraries (GTK 4.14 or newer is required).'
fi

if [ ! -d "$root/$tag" ]; then
    mv "$bundle" "$root/$tag"
fi
ln -s "$tag" "$tmp/current"
mv -Tf "$tmp/current" "$root/current"
ln -sfnT "$root/current/winc-nsh" "$link"
cat > "$apps/dev.wincnsh.app.desktop" <<EOF
[Desktop Entry]
Type=Application
Name=Winc on NSH
Exec="$link" %F
Icon=accessories-text-editor
Categories=Development;TextEditor;
Terminal=false
EOF
echo "Installed Winc on NSH $tag. Open it from the applications menu or run $link."
