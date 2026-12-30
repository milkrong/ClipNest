#!/bin/bash
# Developer ID signing and Apple notarization are not configured.
set -euo pipefail
cd "$(dirname "$0")/.."
version="$(sed -n 's/^version = "\(.*\)"$/\1/p' Cargo.toml | head -1)"
arch="$(uname -m)"
export MACOSX_DEPLOYMENT_TARGET=15.4
features=()
if [[ "${CLIPNEST_GLASS_CANDIDATE:-0}" == 1 ]]; then
  features=(--features glass-default)
fi
cargo build --locked --release --bin clipnest --bin clipnest-mcp "${features[@]}"
# The bundle name, executable name and ID keep existing login items and
# screen recording permission valid.
app="target/bundle/ClipNest Desktop.app"
rm -rf "$app"
mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources"
install -m755 target/release/clipnest target/release/clipnest-mcp "$app/Contents/MacOS/"
install -m644 icons/icon.icns "$app/Contents/Resources/"
install -m644 Info.plist "$app/Contents/"
plutil -replace CFBundleShortVersionString -string "$version" "$app/Contents/Info.plist"
plutil -replace CFBundleVersion -string "$version" "$app/Contents/Info.plist"
plutil -insert ClipNestSourceVersion -string "$version" "$app/Contents/Info.plist"
if [[ "$version" == *-alpha.* ]]; then
  plutil -replace CFBundleShortVersionString -string "${version%-alpha.*}" "$app/Contents/Info.plist"
  plutil -replace CFBundleVersion -string "${version/-alpha./a}" "$app/Contents/Info.plist"
fi
if [[ "${CLIPNEST_GLASS_CANDIDATE:-0}" == 1 ]]; then
  mkdir -p "$app/Contents/Resources/rust-glass-licenses"
  install -m644 vendor/rust-glass/LICENSE-MIT vendor/rust-glass/LICENSE-APACHE vendor/rust-glass/CLIPNEST-PATCH.md "$app/Contents/Resources/rust-glass-licenses/"
  # Explicit recovery after quitting every running copy. Never forces demo mode.
  recovery="$app/Contents/Resources/Start Original UI.command"
  printf '%s\n' '#!/bin/bash' 'cd "$(dirname "$0")/../MacOS"' 'exec ./clipnest --legacy' > "$recovery"
  chmod 755 "$recovery"
fi
plutil -lint "$app/Contents/Info.plist"
for binary in clipnest clipnest-mcp; do
  lipo "$app/Contents/MacOS/$binary" -verify_arch "$arch"
done
codesign --force --sign - "$app/Contents/MacOS/clipnest-mcp"
codesign --force --sign - "$app"
codesign --verify --deep --strict --verbose=2 "$app"
out="${1:-../dist}"
mkdir -p "$out"
ditto -c -k --norsrc --keepParent "$app" "$out/ClipNest-Desktop-$version-macOS-$arch.zip"
