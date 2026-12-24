#!/usr/bin/env bash
set -euo pipefail

version=$(jq -r .version nsh.json)
base="https://github.com/$(jq -r .updater.github nsh.json)/releases/download/v$version"
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
archives=()
previous=()

# NSH infers platforms and versions from filenames. Keep the published names for installers.
archive() {
  local platform=$1 suffix=$2 ext=$3 file="nibloom-v$version-$2.$3"
  test -s "dist/$file"
  ln -s "$PWD/dist/$file" "$work/Nibloom-$version-$platform.$ext"
  archives+=("$work/Nibloom-$version-$platform.$ext")
  if [[ -n $old ]]; then
    local prior="nibloom-v$old-$suffix.$ext"
    test -s "$prior_dir/$prior"
    ln -s "$prior_dir/$prior" "$work/Nibloom-$old-$platform.$ext"
    previous+=(--previous "$work/Nibloom-$old-$platform.$ext")
  fi
}

old=
if [[ $# -gt 0 ]]; then
  prior_dir=$(realpath "$1")
  old=$(jq -er '.version | select(test("^[0-9]+[.][0-9]+[.][0-9]+$"))' "$prior_dir/latest.json")
  [[ $old != "$version" ]]
fi
archive linux-x86_64 linux-x64 tar.gz
archive macos-aarch64 macos-arm64 zip
archive windows-x86_64 windows-x64 zip
nsh update-manifest --out "$work" --base-url "$base" "${previous[@]}" "${archives[@]}"
jq --arg base "$base/nibloom-v$version" '
  .platforms["linux-x86_64"].url = ($base + "-linux-x64.tar.gz") |
  .platforms["macos-aarch64"].url = ($base + "-macos-arm64.zip") |
  .platforms["windows-x86_64"].url = ($base + "-windows-x64.zip")
' "$work/latest.json" > dist/latest.json
find "$work" -name '*.patch' -exec mv -t dist {} +
