#!/usr/bin/env bash
# Runs the app in a virtual X display and saves a screenshot of its window.
#
#   scripts/shot.sh <name> [WxH] [settle-seconds] [-- <nsh run arguments>]
#
# The PNG goes to .amp/in/artifacts/<name>.png. The app is started with `nsh
# run`, so it is the development build; pass arguments after `--` to reach a
# different entry or window size.
set -euo pipefail

name="${1:?usage: shot.sh <name> [WxH] [settle-seconds] [-- nsh run args]}"
size="${2:-1280x800}"
settle="${3:-3}"
shift $(( $# > 3 ? 3 : $# ))
extra=()
if [ "${1:-}" = "--" ]; then shift; extra=("$@"); fi

root="$(cd "$(dirname "$0")/.." && pwd)"
out="$root/.amp/in/artifacts/$name.png"
mkdir -p "$(dirname "$out")"

export PATH="$HOME/.local/bin:$HOME/.cargo/bin:$PATH"

display=""
for n in $(seq 90 120); do
  if [ ! -e "/tmp/.X${n}-lock" ]; then display=":$n"; break; fi
done
[ -n "$display" ] || { echo "shot.sh: no free X display" >&2; exit 1; }

Xvfb "$display" -screen 0 "1920x1200x24" -nolisten tcp > "/tmp/xvfb${display}.log" 2>&1 &
xvfb=$!
app=""
cleanup() {
  [ -z "$app" ] || kill "$app" 2>/dev/null || true
  kill "$xvfb" 2>/dev/null || true
  wait 2>/dev/null || true
}
trap cleanup EXIT
sleep 1

DISPLAY="$display" nsh run --window-size "$size" ${extra+"${extra[@]}"} > "/tmp/shot-$name.log" 2>&1 &
app=$!

window=""
for _ in $(seq 1 240); do
  window="$(DISPLAY="$display" xwininfo -root -tree 2>/dev/null | awk '/"nsh"|"Winc"|com\./ && /[0-9]+x[0-9]+\+/ { print $1; exit }')"
  [ -z "$window" ] || break
  if ! kill -0 "$app" 2>/dev/null; then
    echo "shot.sh: the app exited before its window appeared" >&2
    tail -20 "/tmp/shot-$name.log" >&2
    exit 1
  fi
  sleep 1
done
[ -n "$window" ] || { echo "shot.sh: no window appeared" >&2; tail -20 "/tmp/shot-$name.log" >&2; exit 1; }
sleep "$settle"

DISPLAY="$display" import -window "$window" "$out"
echo "$out"
