#!/bin/bash
# Local testing only. The resulting bundle is ad-hoc signed, not notarized.
set -euo pipefail
cd "$(dirname "$0")/.."
pnpm tauri build --bundles app
cargo build --release --locked --bin clipnest-mcp --manifest-path src-tauri/Cargo.toml
app="src-tauri/target/release/bundle/macos/ClipNest Desktop.app"
helper="$app/Contents/MacOS/clipnest-mcp"
install -m755 src-tauri/target/release/clipnest-mcp "$helper"
codesign --force --sign - "$helper"
codesign --force --sign - "$app"
codesign --verify --deep --strict --verbose=2 "$app"
mkdir -p ../dist
ditto -c -k --sequesterRsrc --keepParent "$app" "../dist/ClipNest-Desktop-0.4.0-macOS-$(uname -m).zip"
