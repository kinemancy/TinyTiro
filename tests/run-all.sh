#!/bin/bash
# Runs every automated check (CLI + app pipeline + bundle metadata).
set -euo pipefail
ROOT="$(cd "$(dirname "$0")/.." && pwd)"
cd "$ROOT"
./tests/run-cli-tests.sh
./tests/run-app-tests.sh
./tests/run-tinytiro-cli-tests.sh
