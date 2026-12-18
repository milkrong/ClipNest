#!/bin/bash
# Run on the matching Debian architecture. First argument is a compiled desktop executable.
set -euo pipefail
bin="${1:?provide the compiled clipnest executable}"
out="${2:-.}"
arch="$(dpkg --print-architecture)"
version="$(python3 -c 'import json,sys; print(json.load(open(sys.argv[1]))["version"])' "$(dirname "$0")/../package.json")"
root="$(mktemp -d)"
chmod 755 "$root"
install -Dm755 "$bin" "$root/usr/bin/clipnest"
install -Dm755 "$(dirname "$bin")/clipnest-mcp" "$root/usr/bin/clipnest-mcp"
install -Dm644 "$(dirname "$0")/../src-tauri/icons/128x128.png" "$root/usr/share/icons/hicolor/128x128/apps/clipnest.png"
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
Version: $version
Architecture: $arch
Section: utils
Priority: optional
Maintainer: ClipNest <clipnest@localhost>
Depends: libwebkit2gtk-4.1-0, libgtk-3-0t64, libayatana-appindicator3-1, xclip, maim, tesseract-ocr, tesseract-ocr-chi-sim, tesseract-ocr-eng
Recommends: fonts-wqy-microhei | fonts-noto-cjk | fonts-wqy-zenhei
Description: ClipNest screenshot and clipboard history for X11
 Local-only clipboard history and optical character recognition.
CONTROL
pkg="$out/ClipNest-Desktop-$version-Linux-$arch.deb"
dpkg-deb --root-owner-group --build "$root" "$pkg"
dpkg-deb --contents "$pkg"
