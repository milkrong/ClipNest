#!/bin/bash
# Run on the matching Debian architecture. First argument is a compiled desktop executable.
set -euo pipefail
bin="${1:?provide the compiled clipnest executable}"
out="${2:-.}"
arch="$(dpkg --print-architecture)"
version="$(sed -n 's/^version = "\(.*\)"$/\1/p' "$(dirname "$0")/../Cargo.toml" | head -1)"
debian_version="${version/-alpha./~alpha.}"
root="$(mktemp -d)"
chmod 755 "$root"
install -Dm755 "$bin" "$root/usr/bin/clipnest"
install -Dm755 "$(dirname "$bin")/clipnest-mcp" "$root/usr/bin/clipnest-mcp"
install -Dm644 "$(dirname "$0")/../icons/128x128.png" "$root/usr/share/icons/hicolor/128x128/apps/clipnest.png"
mkdir -p "$root/DEBIAN" "$root/usr/share/applications" "$out"
cat > "$root/usr/share/applications/clipnest.desktop" <<'DESKTOP'
[Desktop Entry]
Type=Application
Name=ClipNest Desktop
Name[zh_CN]=拾片
Exec=/usr/bin/clipnest
Icon=clipnest
Categories=Utility;
Terminal=false
DESKTOP
cat > "$root/DEBIAN/control" <<CONTROL
Package: clipnest-desktop
Version: $debian_version
Architecture: $arch
Section: utils
Priority: optional
Maintainer: ClipNest <clipnest@localhost>
Depends: libgtk-3-0t64, libayatana-appindicator3-1, libfontconfig1, libfreetype6, libwayland-client0, libxcb-xkb1, libxkbcommon-x11-0, libegl1, libvulkan1, mesa-vulkan-drivers | vulkan-icd, xclip, maim, tesseract-ocr, tesseract-ocr-chi-sim, tesseract-ocr-eng
Recommends: ffmpeg, fonts-wqy-microhei | fonts-noto-cjk | fonts-wqy-zenhei
Description: ClipNest screenshot and clipboard history for X11
 Local-only clipboard history and optical character recognition.
CONTROL
pkg="$out/ClipNest-Desktop-$version-Linux-$arch.deb"
dpkg-deb --root-owner-group --build "$root" "$pkg"
dpkg-deb --contents "$pkg"
