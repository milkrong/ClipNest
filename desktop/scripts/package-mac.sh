#!/bin/bash
# Local testing only. The resulting bundle is ad-hoc signed, not notarized.
set -euo pipefail
cd "$(dirname "$0")/.."
pnpm tauri build --bundles app
app="src-tauri/target/release/bundle/macos/ClipNest Desktop.app"
codesign --force --sign - "$app"
codesign --verify --strict --verbose=2 "$app"
ditto -c -k --sequesterRsrc --keepParent "$app" "dist/ClipNest-Desktop-macOS-$(uname -m).zip"
