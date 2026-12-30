#!/bin/bash
# Local, fixed-isolation preview. This does not use the release packaging path.
set -euo pipefail
cd "$(dirname "$0")/.."
out="${1:-../dist/isolated-preview}"
cargo +1.101.0 build --locked --features glass --bin clipnest-preview -j 3
app="$out/ClipNest-Mac-Glass.app"
mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources"
install -m755 target/debug/clipnest-preview "$app/Contents/MacOS/clipnest-preview"
install -m644 icons/icon.icns "$app/Contents/Resources/icon.icns"
python3 - "$app/Contents/Info.plist" <<'PY'
import plistlib, sys
info = {
    "CFBundleDevelopmentRegion": "zh_CN",
    "CFBundleExecutable": "clipnest-preview",
    "CFBundleName": "ClipNest Liquid Preview",
    "CFBundleDisplayName": "拾片 · Liquid Glass 隔离演示",
    "CFBundleIdentifier": "local.clipnest.preview.macglass",
    "CFBundleIconFile": "icon.icns",
    "CFBundleInfoDictionaryVersion": "6.0",
    "CFBundlePackageType": "APPL",
    "CFBundleShortVersionString": "1.1.0",
    "CFBundleVersion": "1",
    "LSMinimumSystemVersion": "15.4",
    "LSMultipleInstancesProhibited": True,
    "NSHighResolutionCapable": True,
    "NSPrincipalClass": "NSApplication",
}
with open(sys.argv[1], "wb") as f:
    plistlib.dump(info, f)
PY
plutil -lint "$app/Contents/Info.plist"
# Local ad-hoc signature only; no external identity, notarization or network.
codesign --force --sign - "$app"
codesign --verify --deep --strict "$app"
cat > "$out/Try-ClipNest-Mac.command" <<'SH'
#!/bin/zsh
cd -- "${0:A:h}"
exec ./ClipNest-Mac-Glass.app/Contents/MacOS/clipnest-preview
SH
chmod +x "$out/Try-ClipNest-Mac.command"
printf '%s\n' "$app"
