#!/usr/bin/env bash
set -euo pipefail

tag=$1
target=$2
name=nibloom-$tag-$target
stage=target/package/$name
bin=$stage
resources=$stage
mkdir -p dist target/package
mkdir "$stage"

if [[ $target == macos-arm64 ]]; then
  test "$(uname -m)" = arm64
  app=$stage/Nibloom.app
  bin=$app/Contents/MacOS
  resources=$app/Contents/Resources
  mkdir -p "$bin" "$resources"
  plist=$app/Contents/Info.plist
  plutil -create xml1 "$plist"
  plutil -insert CFBundleName -string Nibloom "$plist"
  cp assets/icon.icns "$resources/"
  plutil -insert CFBundleIconFile -string icon.icns "$plist"
  plutil -insert CFBundleIdentifier -string "$(jq -r .id nsh.json)" "$plist"
  plutil -insert CFBundleVersion -string "$(jq -r .build nsh.json)" "$plist"
  plutil -insert CFBundleShortVersionString -string "${tag#v}" "$plist"
  plutil -insert CFBundleExecutable -string nibloom "$plist"
  plutil -insert CFBundlePackageType -string APPL "$plist"
  plutil -insert NSHighResolutionCapable -bool YES "$plist"
  documents=$(jq -c '.fileTypes | map({
    CFBundleTypeName: .name,
    CFBundleTypeRole: (if .role == "editor" then "Editor" else "Viewer" end),
    CFBundleTypeExtensions: .extensions,
    CFBundleTypeMIMETypes: .mimeTypes,
    LSItemContentTypes: .contentTypes,
    LSHandlerRank: "Alternate"
  } | map_values(select(. != null)))' nsh.json)
  plutil -insert CFBundleDocumentTypes -json "$documents" "$plist"
fi

mkdir -p "$resources/nsh/assets"
jq '{id, name, version, build, fileTypes}' nsh.json > "$resources/nsh/app.json"
jq '.updater + {id, name, version, build}' nsh.json > "$resources/nsh/assets/nsh-updater.json"
cp assets/icon.svg "$resources/nsh/assets/"
cp LICENSE NOTICE "$resources/"
cp -R licenses "$resources/"
for file in shims/*/NOTICE shims/*/LICENSE-* assets/fonts/*-OFL.txt; do
  mkdir -p "$resources/$(dirname "$file")"
  cp "$file" "$resources/$file"
done

if [[ $target == windows-x64 ]]; then
  cp target/release/{nibloom.exe,nibloom-pty.exe,OpenConsole.exe,conpty.dll,winc-server-Linux-x86_64} "$bin/"
  (cd target/package && 7z a -tzip "../../dist/$name.zip" "$name")
else
  cp target/release/{nibloom,nibloom-pty} "$bin/"
  if [[ $target == macos-arm64 ]]; then
    codesign --force --sign - "$bin/nibloom-pty"
    codesign --force --sign - "$app"
    codesign --verify --deep --strict "$app"
    ditto -c -k --norsrc --keepParent "$app" "dist/$name.zip"
  else
    tar -C target/package -czf "dist/$name.tar.gz" "$name"
  fi
fi
