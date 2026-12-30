#!/bin/bash
# End-to-end tests for the shared word-join helper and tinyasr-cli.
# Requires: clang, ffmpeg, test clips (scripts/make-test-clips.sh), models
# (scripts/fetch-models.sh), and build/tinyasr-cli (scripts/build-cli.sh).
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/.." && pwd)"
cd "$ROOT"

M="${TINYTIRO_MODEL_DIR:-${TINYASR_MODEL_DIR:-$HOME/.local/share/tinyasr/models}}"
if [ ! -d "$M" ] && [ -d "$HOME/Library/Application Support/TinyTiro/models" ]; then
    M="$HOME/Library/Application Support/TinyTiro/models"
fi
CLI="$ROOT/build/tinyasr-cli"
TMP="$(mktemp -d "${TMPDIR:-/tmp}/tinytiro-cli-tests.XXXXXX")"
trap 'rm -rf "$TMP"' EXIT

PASS=0
FAIL=0
pass() { PASS=$((PASS + 1)); echo "ok   $1"; }
fail() { FAIL=$((FAIL + 1)); echo "FAIL $1" >&2; }

[ -x "$CLI" ] || ./scripts/build-cli.sh >/dev/null

echo "== Word-join unit tests"
if clang -O2 -Wall -Wextra -Werror -I shared shared/tinyasr_join.c tests/test_join.c -o "$TMP/test-join" \
    && "$TMP/test-join" >"$TMP/test-join.log" 2>&1; then
    pass "word-join unit tests ($(grep -c '^ok' "$TMP/test-join.log") assertions)"
else
    cat "$TMP/test-join.log" >&2 || true
    fail "word-join unit tests"
fi

to_raw() {
    ffmpeg -v error -y -i "tests/clips/$1.wav" -f f32le -ac 1 -ar 16000 "$TMP/$1.f32le"
}

run_cli() {
    local lang="$1" clip="$2" out="$TMP/$2.out" err="$TMP/$2.err"
    local pack
    case "$lang" in
        en) pack=en-ru-uk ;;
        fr) pack=fr-de ;;
        tr) pack=tr-az ;;
        *) echo "bad lang $lang" >&2; return 2 ;;
    esac
    "$CLI" --lang "$lang" \
        --model "$M/$pack.tzf" --vad "$M/silero_vad.onnx" --para "$M/tinypar.tpar" \
        --threads 4 < "$TMP/$clip.f32le" >"$out" 2>"$err"
}

echo "== Synthetic clips (CLI, explicit --lang, tinypar enabled)"
for spec in "en-short en" "en-typical en" "en-long en" "fr-typical fr" "tr-typical tr"; do
    set -- $spec
    clip="$1"; lang="$2"
    to_raw "$clip"
    if run_cli "$lang" "$clip"; then
        if cmp -s "$TMP/$clip.out" "tests/expected/$clip.txt"; then
            pass "$clip ($lang) matches expected transcript"
        else
            fail "$clip ($lang) differs from expected transcript"
            diff <(cat "tests/expected/$clip.txt") <(cat "$TMP/$clip.out") | head -20 >&2 || true
        fi
        last_byte="$(tail -c 1 "$TMP/$clip.out" | od -An -tx1 | tr -d ' \n')"
        if [ "$last_byte" != "0a" ]; then
            pass "$clip has no trailing newline"
        else
            fail "$clip unexpectedly ends with a newline"
        fi
    else
        fail "$clip ($lang) CLI exited non-zero: $(cat "$TMP/$clip.err")"
    fi
done

if grep -q $'\n\n' "tests/expected/en-long.txt"; then
    pass "en-long expected transcript contains paragraph breaks (\\n\\n)"
else
    fail "en-long expected transcript has no paragraph breaks"
fi

echo "== Silence and very short clips"
for clip in silence very-short; do
    to_raw "$clip"
    if run_cli en "$clip"; then
        if [ ! -s "$TMP/$clip.out" ]; then
            pass "$clip produces empty transcript (no paste) and exits 0"
        else
            fail "$clip unexpectedly produced bytes: $(wc -c < "$TMP/$clip.out")"
        fi
    else
        fail "$clip CLI exited non-zero: $(cat "$TMP/$clip.err")"
    fi
done

echo "== Model pack language probes"
for spec in "en-ru-uk en" "fr-de fr" "tr-az tr"; do
    set -- $spec
    pack="$1"; lang="$2"
    if "$CLI" --probe --model "$M/$pack.tzf" --vad "$M/silero_vad.onnx" --lang "$lang" \
        >"$TMP/probe-$pack.out" 2>"$TMP/probe-$pack.err"; then
        pass "$pack contains '$lang' ($(tr '\n' ' ' < "$TMP/probe-$pack.out"))"
    else
        fail "$pack probe did not find '$lang'"
    fi
done
if ! "$CLI" --probe --model "$M/en-ru-uk.tzf" --vad "$M/silero_vad.onnx" --lang tr >/dev/null 2>&1; then
    pass "probe rejects a language not in the pack (en-ru-uk vs tr)"
else
    fail "probe wrongly accepted tr in en-ru-uk"
fi

echo "== Model cache does not include tinylid.bin"
if [ ! -e "$M/tinylid.bin" ]; then
    pass "tinylid.bin absent from model cache (no auto-detect path)"
else
    fail "tinylid.bin unexpectedly present in model cache"
fi

echo
echo "CLI tests: $PASS passed, $FAIL failed"
[ "$FAIL" -eq 0 ]
