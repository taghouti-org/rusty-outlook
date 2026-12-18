#!/bin/bash
set -euo pipefail

app="target/Rusty Outlook.app"
plist="$app/Contents/Info.plist"
version=$(cargo metadata --format-version 1 --no-deps --locked | jq -r '.packages[0].version')
icons="target/RustyOutlook.iconset"
mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources" "$icons" target/dist
install -m 755 target/release/rusty-outlook "$app/Contents/MacOS/rusty-outlook"
install -m 644 LICENSE "$app/Contents/Resources/LICENSE.txt"
for size in 16 32 128 256 512; do
    hi=$((size * 2))
    sips -z "$size" "$size" assets/icon-1024.png --out "$icons/icon_${size}x${size}.png" >/dev/null
    sips -z "$hi" "$hi" assets/icon-1024.png --out "$icons/icon_${size}x${size}@2x.png" >/dev/null
done
iconutil -c icns "$icons" -o "$app/Contents/Resources/RustyOutlook.icns"

plutil -create xml1 "$plist"
plutil -insert CFBundleExecutable -string rusty-outlook "$plist"
plutil -insert CFBundleIdentifier -string com.github.max-gulda.rusty-outlook "$plist"
plutil -insert CFBundleName -string "Rusty Outlook" "$plist"
plutil -insert CFBundleIconFile -string "RustyOutlook.icns" "$plist"
plutil -insert CFBundlePackageType -string APPL "$plist"
plutil -insert CFBundleShortVersionString -string "$version" "$plist"
plutil -insert CFBundleVersion -string "$version" "$plist"
plutil -insert NSHighResolutionCapable -bool YES "$plist"
plutil -lint "$plist"

codesign --force --sign - --timestamp=none "$app"
ditto -c -k --keepParent "$app" "target/dist/rusty-outlook-macos-$(uname -m).zip"
