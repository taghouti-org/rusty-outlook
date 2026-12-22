#!/bin/bash
set -euo pipefail

bin=target/release/rusty-outlook
root=target/debian/rusty-outlook
arch=$(dpkg --print-architecture)
version=$(cargo metadata --format-version 1 --no-deps --locked | jq -r '.packages[0].version')
glibc=$(objdump -T "$bin" | grep -oE 'GLIBC_[0-9.]+' | cut -d_ -f2 | sort -Vu | tail -1)
test -n "$glibc"
desktop-file-validate packaging/rusty-outlook.desktop
mkdir -p target/dist "$root/DEBIAN"
install -Dm755 "$bin" "$root/usr/bin/rusty-outlook"
install -Dm644 LICENSE "$root/usr/share/doc/rusty-outlook/copyright"
install -Dm644 packaging/rusty-outlook.desktop "$root/usr/share/applications/rusty-outlook.desktop"
install -Dm644 assets/rusty-outlook.svg "$root/usr/share/icons/hicolor/scalable/apps/rusty-outlook.svg"

cat > "$root/DEBIAN/control" <<CONTROL
Package: rusty-outlook
Version: $version
Architecture: $arch
Section: mail
Priority: optional
Maintainer: taghouttarek <202666782+taghouttarek@users.noreply.github.com>
Homepage: https://github.com/taghouti-org/rusty-outlook
Depends: libc6 (>= $glibc), libgcc-s1, libegl1, libgl1, libwayland-client0, libx11-6, libxi6, libxrandr2, libxcursor1, libxkbcommon0, libxkbcommon-x11-0, curl
Recommends: pkexec | policykit-1, xdg-utils, xdg-desktop-portal | zenity
Suggests: google-chrome-stable | chromium | microsoft-edge-stable | brave-browser
Description: Unofficial Outlook mail and calendar client
 Manage mail and calendar events in a native desktop app. Sign in with
 a separate Chromium-based browser profile or explore the offline demo.
CONTROL
dpkg-deb --build --root-owner-group "$root" "target/dist/rusty-outlook_${version}_${arch}.deb"
tar --numeric-owner --owner=0 --group=0 -czf "target/dist/rusty-outlook-linux-$(uname -m).tar.gz" LICENSE -C target/release rusty-outlook
