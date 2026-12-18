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
Maintainer: Max-Gulda <100098993+Max-Gulda@users.noreply.github.com>
Homepage: https://github.com/Max-Gulda/rusty-outlook
Depends: libc6 (>= $glibc), libdbus-1-3, libgcc-s1, libegl1, libgl1, libwayland-client0, libx11-6, libxi6, libxrandr2, libxcursor1, libxkbcommon0, libxkbcommon-x11-0, libwebkit2gtk-4.1-0, libgtk-3-0t64 | libgtk-3-0
Recommends: xdg-utils, xdg-desktop-portal | zenity, adwaita-icon-theme
Description: Unofficial Outlook mail and calendar client
 Open Outlook on the web in a desktop window, or use the optional
 Microsoft Graph client and offline demo mailbox.
CONTROL
dpkg-deb --build --root-owner-group "$root" "target/dist/rusty-outlook_${version}_${arch}.deb"
tar -czf "target/dist/rusty-outlook-linux-$(uname -m).tar.gz" LICENSE -C target/release rusty-outlook
