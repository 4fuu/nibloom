#!/usr/bin/env bash
set -euo pipefail

# The cask updates itself; keep the declaration when updating the cask.
grep -q '^  auto_updates true$' Casks/nibloom.rb

tag=v$(jq -r .version nsh.json)
base="https://github.com/$(jq -r .updater.github nsh.json)/releases/download/$tag"
asset() {
  local file="nibloom-$tag-$1"
  test -s "dist/$file"
  local digest
  digest=$(sha256sum "dist/$file")
  jq -n --arg url "$base/$file" --arg sha256 "${digest%% *}" \
    --argjson size "$(stat -c %s "dist/$file")" '{url: $url, sha256: $sha256, size: $size}'
}

linux=$(asset linux-x64.tar.gz)
mac=$(asset macos-arm64.zip)
windows=$(asset windows-x64.zip)
jq --argjson linux "$linux" --argjson mac "$mac" --argjson windows "$windows" \
  '{id, version, platforms: {"linux-x86_64": $linux, "macos-aarch64": $mac, "windows-x86_64": $windows}}' \
  nsh.json > dist/latest.json
