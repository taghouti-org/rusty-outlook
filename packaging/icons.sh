#!/bin/bash
# Regenerate the checked-in icons from the repository root with librsvg2-bin and icoutils.
set -euo pipefail

mkdir -p target/icons
for size in 16 24 32 48 64 128 256 1024; do
    rsvg-convert -w "$size" -h "$size" assets/rusty-outlook.svg -o "target/icons/$size.png"
done
cp target/icons/128.png assets/icon.png
cp target/icons/1024.png assets/icon-1024.png
icotool --create --output=assets/icon.ico target/icons/{16,24,32,48,64}.png \
    --raw=target/icons/128.png --raw=target/icons/256.png
