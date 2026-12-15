#!/bin/bash
# Developer ID signing and Apple notarization are not configured.
set -euo pipefail
cd "$(dirname "$0")/.."
version="$(node -p "require('./package.json').version")"
arch="$(uname -m)"
pnpm build
cargo build --manifest-path src-tauri/Cargo.toml --locked --release --features custom-protocol --bins
pnpm tauri bundle --ci --bundles app
app="src-tauri/target/release/bundle/macos/ClipNest Desktop.app"
helper="$app/Contents/MacOS/clipnest-mcp"
install -m755 src-tauri/target/release/clipnest-mcp "$helper"
lipo "$helper" -verify_arch "$arch"
lipo "$app/Contents/MacOS/clipnest" -verify_arch "$arch"
codesign --force --sign - "$helper"
codesign --force --sign - "$app"
codesign --verify --deep --strict --verbose=2 "$app"
out="${1:-../dist}"
mkdir -p "$out"
ditto -c -k --norsrc --keepParent "$app" "$out/ClipNest-Desktop-$version-macOS-$arch.zip"
