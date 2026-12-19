#!/usr/bin/env bash
set -euo pipefail

name=${1:?usage: shot.sh <name> [file-or-directory]}
shift
root=$(cd "$(dirname "$0")/.." && pwd)
cd "$root"
cargo build --locked -j 2
mkdir -p .amp/in/artifacts
out="$root/.amp/in/artifacts/$name.png"
xvfb-run -a -s '-screen 0 1600x1000x24' bash -eu -s -- "$out" "$@" <<'EOF'
out=$1
shift
"${CARGO_TARGET_DIR:-target}/debug/winc-nsh" --new-instance "$@" &
app=$!
trap 'kill "$app" 2>/dev/null || true' EXIT
for _ in {1..100}; do
  kill -0 "$app"
  window=$(xwininfo -root -tree | awk '/[0-9][0-9][0-9]x[0-9][0-9][0-9]/ {print $1; exit}')
  if [[ -n $window ]]; then
    sleep 3
    import -window "$window" "$out"
    exit 0
  fi
  sleep 0.2
done
echo "No editor window appeared" >&2
exit 1
EOF
echo "$out"
