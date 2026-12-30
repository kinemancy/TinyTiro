#!/bin/bash
# Compiles the tinyasr-cli C harness against libtinyasr.a.
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/.." && pwd)"
LIB="$ROOT/tinyasr/target/release/libtinyasr.a"
if [ ! -f "$LIB" ]; then
    "$ROOT/scripts/build-tinyasr.sh"
fi

mkdir -p "$ROOT/build"
OUT="$ROOT/build/tinyasr-cli"
echo "==> Compiling $OUT"
clang -O2 -Wall -Wextra -Werror \
    -I "$ROOT/tinyasr/include" -I "$ROOT/shared" \
    "$ROOT/cli/tinyasr-cli.c" "$ROOT/shared/tinyasr_join.c" "$LIB" \
    -lm -lpthread -ldl \
    -o "$OUT"
echo "==> Built $OUT"
