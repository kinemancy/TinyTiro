#!/bin/bash
# Packages TinyTiro for Linux x86_64 as TinyTiro-Linux.tar.gz and a .deb.
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/.." && pwd)"
cd "$ROOT"

VERSION="0.1.0-dev"
ARCH="amd64"
PKG="tinytiro_${VERSION}_${ARCH}"
STAGE="$ROOT/build/$PKG"
BIN="$ROOT/apps/linux/target/release/tinytiro-linux"
CLI="$ROOT/target/release/tinytiro"

if [ ! -x "$BIN" ]; then
    echo "Build apps/linux first: cargo build --release --manifest-path apps/linux/Cargo.toml" >&2
    exit 1
fi

rm -rf "$STAGE"
mkdir -p "$STAGE/DEBIAN" "$STAGE/usr/bin" "$STAGE/usr/share/doc/tinytiro"

cat > "$STAGE/DEBIAN/control" <<EOF
Package: tinytiro
Version: ${VERSION}
Section: utils
Priority: optional
Architecture: ${ARCH}
Depends: libc6, libasound2t64 | libasound2, libx11-6, libxtst6
Maintainer: Kinemancy <support@kinemancy.com>
Description: Local hotkey dictation over tinyasr (X11 full, Wayland via DE shortcut)
EOF

cp "$BIN" "$STAGE/usr/bin/tinytiro-linux"
if [ -x "$CLI" ]; then
    cp "$CLI" "$STAGE/usr/bin/tinytiro"
fi
cp "$ROOT/LICENSE" "$ROOT/LICENSE-tinyasr" "$ROOT/NOTICE" "$STAGE/usr/share/doc/tinytiro/"
cp "$ROOT/docs/verification-linux.md" "$STAGE/usr/share/doc/tinytiro/"

if command -v dpkg-deb >/dev/null 2>&1; then
    dpkg-deb --build "$STAGE" "$ROOT/build/${PKG}.deb"
    echo "==> Packaged $ROOT/build/${PKG}.deb"
else
    echo "dpkg-deb not found; staged package tree at $STAGE"
fi

TAR_STAGE="$ROOT/build/TinyTiro-Linux"
rm -rf "$TAR_STAGE"
mkdir -p "$TAR_STAGE"
cp "$BIN" "$TAR_STAGE/tinytiro-linux"
if [ -x "$CLI" ]; then
    cp "$CLI" "$TAR_STAGE/tinytiro"
fi
cp "$ROOT/LICENSE" "$ROOT/LICENSE-tinyasr" "$ROOT/NOTICE" "$TAR_STAGE/"
cp "$ROOT/docs/verification-linux.md" "$TAR_STAGE/CHECKLIST.md"
rm -f "$ROOT/build/TinyTiro-Linux.tar.gz"
tar -czf "$ROOT/build/TinyTiro-Linux.tar.gz" -C "$ROOT/build" "TinyTiro-Linux"
echo "==> Packaged $ROOT/build/TinyTiro-Linux.tar.gz"
