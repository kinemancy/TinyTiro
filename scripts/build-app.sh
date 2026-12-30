#!/bin/bash
# Builds TinyTiro.app (Swift/AppKit menu-bar app) linking libtinyasr.a through
# the shared C shim, signs it with a stable identity when available, and
# installs it to ~/Applications/TinyTiro.app.
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/.." && pwd)"
cd "$ROOT"

LIB="$ROOT/tinyasr/target/release/libtinyasr.a"
if [ ! -f "$LIB" ]; then
    "$ROOT/scripts/build-tinyasr.sh"
fi

if ! command -v swiftc >/dev/null 2>&1; then
    echo "swiftc not found. Install Xcode / Command Line Tools." >&2
    exit 1
fi

if ! command -v cargo >/dev/null 2>&1; then
    echo "cargo not found. Install Rust (https://rustup.rs)." >&2
    exit 1
fi

mkdir -p "$ROOT/build"
echo "==> Building shared core (Rust, release)"
(cd "$ROOT" && MACOSX_DEPLOYMENT_TARGET="${MACOSX_DEPLOYMENT_TARGET:-14.0}" cargo build --release -p tinytiro-core)
CORE_LIB="$ROOT/target/release/libtinytiro_core.a"

APP="$ROOT/build/TinyTiro.app"
echo "==> Assembling $APP"
rm -rf "$APP"
mkdir -p "$APP/Contents/MacOS" "$APP/Contents/Resources"

echo "==> Compiling TinyTiro (Swift, release)"
ARCH="$(uname -m)"
BIN="$APP/Contents/MacOS/TinyTiro"
swiftc -O -swift-version 5 \
    -target "${ARCH}-apple-macos14.0" \
    -import-objc-header "$ROOT/apps/macos/Bridging.h" \
    -I "$ROOT/core/include" -I "$ROOT/tinyasr/include" -I "$ROOT/shared" \
    "$ROOT"/apps/macos/Sources/TinyTiro/*.swift "$ROOT/design/TinyTiroTokens.swift" "$CORE_LIB" \
    -framework AppKit \
    -framework AVFoundation \
    -framework Carbon \
    -framework ApplicationServices \
    -framework CoreGraphics \
    -framework UserNotifications \
    -framework ServiceManagement \
    -lm -lpthread -ldl \
    -o "$BIN"

cp "$ROOT/apps/macos/Info.plist" "$APP/Contents/Info.plist"
cp "$ROOT/LICENSE" "$APP/Contents/Resources/LICENSE"
cp "$ROOT/LICENSE-tinyasr" "$APP/Contents/Resources/LICENSE-tinyasr"
cp "$ROOT/NOTICE" "$APP/Contents/Resources/NOTICE.txt"

echo "==> Signing"
IDENTITY="${CODESIGN_IDENTITY:-}"
if [ -z "$IDENTITY" ]; then
    IDENTITY="$(security find-identity -v -p codesigning 2>/dev/null | sed -n 's/.*"\(Apple Development:.*\)"/\1/p' | head -1 || true)"
fi
if [ -n "$IDENTITY" ]; then
    echo "    identity: $IDENTITY"
    codesign --force --sign "$IDENTITY" "$APP"
else
    echo "    identity: ad-hoc (rebuilds may reset TCC permissions)"
    codesign --force --sign - "$APP"
fi
codesign --verify --deep --strict "$APP"

INSTALL_DIR="${INSTALL_DIR:-$HOME/Applications}"
if [ "${SKIP_INSTALL:-0}" != "1" ]; then
    echo "==> Installing to $INSTALL_DIR/TinyTiro.app"
    mkdir -p "$INSTALL_DIR"
    rm -rf "$INSTALL_DIR/TinyTiro.app"
    ditto "$APP" "$INSTALL_DIR/TinyTiro.app"
    codesign --verify --deep --strict "$INSTALL_DIR/TinyTiro.app"
fi

echo "==> Built $APP"
