#!/bin/bash
# Builds the `tinytiro` CLI over tinytiro-core (shared Rust core).
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/.." && pwd)"
cd "$ROOT"

if [ ! -f "$ROOT/tinyasr/target/release/libtinyasr.a" ]; then
    "$ROOT/scripts/build-tinyasr.sh"
fi

MACOSX_DEPLOYMENT_TARGET="${MACOSX_DEPLOYMENT_TARGET:-14.0}" \
    cargo build --release -p tinytiro-cli

mkdir -p "$ROOT/build"
cp "$ROOT/target/release/tinytiro" "$ROOT/build/tinytiro"
echo "==> Built $ROOT/build/tinytiro"
