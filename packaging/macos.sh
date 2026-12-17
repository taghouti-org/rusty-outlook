#!/bin/bash
set -euo pipefail

app="target/Rusty Outlook.app"
plist="$app/Contents/Info.plist"
version=$(cargo metadata --format-version 1 --no-deps --locked | jq -r '.packages[0].version')
mkdir -p "$app/Contents/MacOS" target/dist
install -m 755 target/release/rusty-outlook "$app/Contents/MacOS/rusty-outlook"

plutil -create xml1 "$plist"
plutil -insert CFBundleExecutable -string rusty-outlook "$plist"
plutil -insert CFBundleIdentifier -string com.github.max-gulda.rusty-outlook "$plist"
plutil -insert CFBundleName -string "Rusty Outlook" "$plist"
plutil -insert CFBundlePackageType -string APPL "$plist"
plutil -insert CFBundleShortVersionString -string "$version" "$plist"
plutil -insert CFBundleVersion -string "$version" "$plist"
plutil -insert NSHighResolutionCapable -bool YES "$plist"
plutil -lint "$plist"

codesign --force --sign - --timestamp=none "$app"
ditto -c -k --keepParent "$app" "target/dist/rusty-outlook-macos-$(uname -m).zip"
