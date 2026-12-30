#!/bin/bash
# Regenerate (or --check) catalog/manifest.json from the pinned tinyasr checkout.
set -euo pipefail
ROOT="$(cd "$(dirname "$0")/.." && pwd)"
exec python3 "$ROOT/catalog/generate.py" "$@"
