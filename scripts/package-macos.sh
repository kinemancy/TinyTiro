#!/bin/bash
# Packages build/TinyTiro.app as build/TinyTiro-macOS.zip for a GitHub Release.
# Run after ./scripts/build-app.sh. Uses the host architecture (Apple silicon arm64
# on M-series Macs) and the ad-hoc or local signing identity from build-app.sh.
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/.." && pwd)"
cd "$ROOT"

APP="${APP:-$ROOT/build/TinyTiro.app}"
OUT="${OUT:-$ROOT/build/TinyTiro-macOS.zip}"

if [ ! -d "$APP" ]; then
    echo "Error: $APP not found. Run ./scripts/build-app.sh first." >&2
    exit 1
fi
codesign --verify --deep --strict "$APP"
rm -f "$OUT"
ditto -c -k --sequesterRsrc --keepParent "$APP" "$OUT"
echo "==> Packaged $OUT ($(du -h "$OUT" | cut -f1))"
echo "    Upload with: gh release create v0.1.0-macos-sample \"$OUT#TinyTiro-macOS.zip\" --prerelease --title \"TinyTiro macOS sample build\" --notes \"macOS 14+ sample build\""
