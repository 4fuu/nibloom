#!/usr/bin/env bash
set -euo pipefail

tag=$1
target=$2
name=winc-nsh-$tag-$target
stage=target/package/$name
bin=$stage
resources=$stage
mkdir -p dist target/package
mkdir "$stage"

if [[ $target == macos-arm64 ]]; then
  test "$(uname -m)" = arm64
  app=$stage/Winc.app
  bin=$app/Contents/MacOS
  resources=$app/Contents/Resources
  mkdir -p "$bin" "$resources"
  plist=$app/Contents/Info.plist
  plutil -create xml1 "$plist"
  plutil -insert CFBundleName -string Winc "$plist"
  plutil -insert CFBundleIdentifier -string "$(jq -r .id nsh.json)" "$plist"
  plutil -insert CFBundleVersion -string "$(jq -r .build nsh.json)" "$plist"
  plutil -insert CFBundleShortVersionString -string "${tag#v}" "$plist"
  plutil -insert CFBundleExecutable -string winc-nsh "$plist"
  plutil -insert CFBundlePackageType -string APPL "$plist"
  plutil -insert NSHighResolutionCapable -bool YES "$plist"
fi

cp LICENSE NOTICE "$resources/"
cp -R licenses "$resources/"
for file in shims/*/NOTICE shims/*/LICENSE-* assets/fonts/*-OFL.txt; do
  mkdir -p "$resources/$(dirname "$file")"
  cp "$file" "$resources/$file"
done

if [[ $target == windows-x64 ]]; then
  cp target/release/{winc-nsh.exe,winc-pty.exe,OpenConsole.exe,conpty.dll} "$bin/"
  7z a -tzip "dist/$name.zip" "$stage"
else
  cp target/release/{winc-nsh,winc-pty} "$bin/"
  if [[ $target == macos-arm64 ]]; then
    codesign --force --sign - "$bin/winc-pty"
    codesign --force --sign - "$app"
    codesign --verify --deep --strict "$app"
    ditto -c -k --keepParent "$app" "dist/$name.zip"
  else
    tar -C target/package -czf "dist/$name.tar.gz" "$name"
  fi
fi
