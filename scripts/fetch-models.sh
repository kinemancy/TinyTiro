#!/bin/bash
# Downloads/gunzips the tinyasr model packs for pinned EN/FR/TR dictation and
# verifies that each pack contains the expected language code via tinyasr_lang().
#
# Cache: ~/.local/share/tinyasr/models/ (override with MODEL_DIR=...)
#   en-ru-uk.tzf, fr-de.tzf, tr-az.tzf, silero_vad.onnx, tinypar.tpar
# tinylid.bin is intentionally NOT fetched (no auto-detect in v1).
#
# Usage: scripts/fetch-models.sh [--force]
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/.." && pwd)"
UPSTREAM_COMMIT="c2e03f26442ab2e4b9e14c3919a85eede2f86d84"
UPSTREAM_RAW="https://raw.githubusercontent.com/dkaraush/tinyasr/${UPSTREAM_COMMIT}/models"
OUT="${MODEL_DIR:-$HOME/.local/share/tinyasr/models}"
FORCE=0
for arg in "$@"; do
    case "$arg" in
        -f|--force) FORCE=1 ;;
        -h|--help) sed -n '2,12p' "$0" | sed 's/^# \{0,1\}//'; exit 0 ;;
        *) echo "Unknown argument: $arg" >&2; exit 2 ;;
    esac
done

# archive in tinyasr/models | uncompressed target | SHA-256 of the .gz archive
MODELS=(
    "en-ru-uk.tzf.gz|en-ru-uk.tzf|5215d4e6c90b9c119f1267862d83833ba5b6ea9c28c5df4ebefe4265e26f2f53|en"
    "fr-de.tzf.gz|fr-de.tzf|bad824503ae2250abab9004e36e863746e540209e01200a2294314e185a6b226|fr"
    "tr-az.tzf.gz|tr-az.tzf|84120b4649fa4d0d44888ef149d03cac9e4cdfd895d3dd17739f07cc63c85f67|tr"
    "silero_vad.onnx.gz|silero_vad.onnx|4f4fd094f7d05a852d037c5c190c91fd2c0b87047f4f788da63ad7322e7fbc13|"
    "tinypar.tpar.gz|tinypar.tpar|e8b35212b43fd673de7fd86ced813fe44a2b126132a52b1c394d227e04917f4c|"
)

sha256() {
    if command -v shasum >/dev/null 2>&1; then
        shasum -a 256 "$1" | awk '{print $1}'
    else
        sha256sum "$1" | awk '{print $1}'
    fi
}

verify() {
    local file="$1" expected="$2" actual
    actual="$(sha256 "$file")"
    if [ "$actual" != "$expected" ]; then
        echo "Error: SHA-256 mismatch for $file" >&2
        echo "  expected $expected" >&2
        echo "  got      $actual" >&2
        return 1
    fi
}

TMP="$(mktemp -d "${TMPDIR:-/tmp}/tinyasr-models.XXXXXX")"
trap 'rm -rf "$TMP"' EXIT
mkdir -p "$OUT"

for entry in "${MODELS[@]}"; do
    IFS='|' read -r archive target checksum lang <<< "$entry"
    dest="$OUT/$target"
    if [ -f "$dest" ] && [ "$FORCE" -eq 0 ]; then
        echo "==> $target already present ($(du -h "$dest" | cut -f1))"
        continue
    fi

    gz="$TMP/$archive"
    if [ -f "$ROOT/tinyasr/models/$archive" ] && verify "$ROOT/tinyasr/models/$archive" "$checksum" 2>/dev/null; then
        cp "$ROOT/tinyasr/models/$archive" "$gz"
        echo "==> $archive: using local tinyasr checkout copy"
    else
        echo "==> $archive: downloading from pinned upstream commit"
        curl -fL --retry 3 --connect-timeout 20 -o "$gz" "$UPSTREAM_RAW/$archive"
        verify "$gz" "$checksum"
    fi

    gzip -dc "$gz" > "$TMP/$target"
    mv -f "$TMP/$target" "$dest"
    echo "    unpacked $dest ($(du -h "$dest" | cut -f1))"
done

# Verify each language pack loads and contains the pinned language code.
CLI="$ROOT/build/tinyasr-cli"
if [ ! -x "$CLI" ]; then
    echo "==> Building tinyasr-cli for model verification"
    "$ROOT/scripts/build-cli.sh" >/dev/null
fi
VAD="$OUT/silero_vad.onnx"
for entry in "${MODELS[@]}"; do
    IFS='|' read -r archive target checksum lang <<< "$entry"
    if [ -n "$lang" ]; then
        if "$CLI" --probe --model "$OUT/$target" --vad "$VAD" --lang "$lang" >/dev/null; then
            echo "==> verified $target contains '$lang' via tinyasr_lang()"
        else
            echo "Error: $target does not contain expected language '$lang'" >&2
            exit 1
        fi
    fi
done
[ -f "$OUT/tinypar.tpar" ] || { echo "Error: tinypar.tpar missing" >&2; exit 1; }
echo "Models are in $OUT"
