#!/bin/bash
# Builds upstream tinyasr (Rust static library + C headers) reproducibly.
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/.." && pwd)"
UPSTREAM_URL="https://github.com/dkaraush/tinyasr.git"
UPSTREAM_COMMIT="c2e03f26442ab2e4b9e14c3919a85eede2f86d84"
SRC="$ROOT/tinyasr"

if [ ! -d "$SRC/.git" ]; then
    echo "==> Cloning tinyasr"
    git clone "$UPSTREAM_URL" "$SRC"
fi
if [ "$(git -C "$SRC" rev-parse HEAD)" != "$UPSTREAM_COMMIT" ]; then
    echo "==> Checking out pinned tinyasr commit $UPSTREAM_COMMIT"
    git -C "$SRC" fetch --all --tags
    git -C "$SRC" checkout --detach "$UPSTREAM_COMMIT"
fi

echo "==> Building libtinyasr.a (release, c-api)"
(cd "$SRC" && cargo build --release --features c-api)

LIB="$SRC/target/release/libtinyasr.a"
if [ ! -f "$LIB" ] && [ -f "$SRC/target/release/tinyasr.lib" ]; then
    LIB="$SRC/target/release/tinyasr.lib"
fi
[ -f "$LIB" ] || { echo "Error: static library was not produced under $SRC/target/release" >&2; exit 1; }
echo "==> Built $LIB ($(du -h "$LIB" | cut -f1))"
echo "==> Headers: $SRC/include/tinyasr.h, $SRC/include/tinylid.h"
