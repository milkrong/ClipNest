#!/bin/bash
set -euo pipefail
cd "$(dirname "$0")/.."
swift build -c release
app="$PWD/dist/ClipNest.app"
mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources" .build/ClipNest.iconset
swift scripts/Icon.swift .build/ClipNest.iconset
iconutil --convert icns .build/ClipNest.iconset --output "$app/Contents/Resources/ClipNest.icns"
cp "$(swift build -c release --show-bin-path)/ClipNest" "$app/Contents/MacOS/ClipNest"
cat > "$app/Contents/Info.plist" <<'PLIST'
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0"><dict>
<key>CFBundleExecutable</key><string>ClipNest</string>
<key>CFBundleName</key><string>ClipNest</string>
<key>CFBundleDisplayName</key><string>拾片 ClipNest</string>
<key>CFBundleIdentifier</key><string>local.clipnest.desktop</string>
<key>CFBundleIconFile</key><string>ClipNest</string>
<key>CFBundlePackageType</key><string>APPL</string>
<key>CFBundleShortVersionString</key><string>0.1.0</string>
<key>CFBundleVersion</key><string>1</string>
<key>LSUIElement</key><true/>
<key>LSMinimumSystemVersion</key><string>15.4</string>
<key>NSHighResolutionCapable</key><true/>
<key>NSScreenCaptureUsageDescription</key><string>仅在你拖动选区后获取该区域，并复制到本机剪贴板。</string>
</dict></plist>
PLIST
plutil -lint "$app/Contents/Info.plist"
codesign --force --sign - "$app"
codesign --verify --strict --verbose=2 "$app"
