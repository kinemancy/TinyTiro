#!/bin/bash
# Headless verification of TinyTiro.app's transcription pipeline (the same
# TranscriptionService + warm-model path the menu-bar app uses) and bundle
# metadata. Live microphone/Accessibility/hotkey/paste checks need a GUI user
# and are listed in docs/verification.md.
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/.." && pwd)"
cd "$ROOT"

APP="${APP:-$ROOT/build/TinyTiro.app}"
BIN="$APP/Contents/MacOS/TinyTiro"
# Model directory lookup: TINYTIRO_MODEL_DIR, then TINYASR_MODEL_DIR alias, then cache.
# Core also migrates an existing ~/.local/share/tinyasr/models cache automatically.
if [ -z "${TINYTIRO_MODEL_DIR:-}" ] && [ -n "${TINYASR_MODEL_DIR:-}" ]; then
    TINYTIRO_MODEL_DIR="$TINYASR_MODEL_DIR"
fi
if [ -z "${TINYTIRO_MODEL_DIR:-}" ]; then
    if [ -d "$HOME/Library/Application Support/TinyTiro/models" ]; then
        TINYTIRO_MODEL_DIR="$HOME/Library/Application Support/TinyTiro/models"
    elif [ -d "$HOME/.local/share/tinyasr/models" ]; then
        TINYTIRO_MODEL_DIR="$HOME/.local/share/tinyasr/models"
    else
        TINYTIRO_MODEL_DIR="$HOME/.local/share/tinyasr/models"
    fi
fi
export TINYTIRO_MODEL_DIR
M="$TINYTIRO_MODEL_DIR"
TMP="$(mktemp -d "${TMPDIR:-/tmp}/tinytiro-app-tests.XXXXXX")"
trap 'rm -rf "$TMP"' EXIT
# Headless tests use an isolated core data dir and never seed from old defaults.
export TINYTIRO_DATA_DIR="$TMP/app-data"
export TINYTIRO_NO_MIGRATE=1

PASS=0
FAIL=0
pass() { PASS=$((PASS + 1)); echo "ok   $1"; }
fail() { FAIL=$((FAIL + 1)); echo "FAIL $1" >&2; }

[ -x "$BIN" ] || ./scripts/build-app.sh >/dev/null

to_raw() {
    ffmpeg -v error -y -i "tests/clips/$1.wav" -f f32le -ac 1 -ar 16000 "$TMP/$1.f32le"
}

echo "== Bundle metadata"
plutil -extract CFBundleIdentifier raw "$APP/Contents/Info.plist" | grep -qx "com.kinemancy.tinytiro" \
    && pass "bundle ID is com.kinemancy.tinytiro" || fail "bundle ID mismatch"
[ "$(plutil -extract LSUIElement raw "$APP/Contents/Info.plist")" = "true" ] \
    && pass "LSUIElement=true" || fail "LSUIElement not true"
plutil -extract NSMicrophoneUsageDescription raw "$APP/Contents/Info.plist" >/dev/null \
    && pass "NSMicrophoneUsageDescription present" || fail "NSMicrophoneUsageDescription missing"
LSMIN="$(plutil -extract LSMinimumSystemVersion raw "$APP/Contents/Info.plist")"
case "$LSMIN" in
    14.*|1[5-9].*|[2-9][0-9].*) pass "LSMinimumSystemVersion=$LSMIN (>=14.0)" ;;
    *) fail "LSMinimumSystemVersion=$LSMIN is below 14.0" ;;
esac
if codesign --verify --deep --strict "$APP" 2>/dev/null; then
    pass "codesign verifies ($(codesign -dv --verbose=2 "$APP" 2>&1 | sed -n 's/^Authority=//p' | head -1))"
else
    fail "codesign verification failed"
fi
if otool -L "$BIN" | grep -Eq 'Electron|ffmpeg'; then
    fail "binary links Electron/ffmpeg"
else
    pass "native binary (no Electron/ffmpeg linkage)"
fi

echo "== Exact transcripts through app pipeline (paragraphed, exact tinyasr output)"
for spec in "en-short en" "en-typical en" "en-long en" "fr-typical fr" "tr-typical tr"; do
    set -- $spec
    clip="$1"; lang="$2"
    to_raw "$clip"
    if "$BIN" --transcribe-raw "$TMP/$clip.f32le" --lang "$lang" >"$TMP/$clip.out" 2>"$TMP/$clip.err"; then
        if cmp -s "$TMP/$clip.out" "tests/expected/$clip.txt"; then
            pass "$clip ($lang) matches tinyasr-cli output byte-for-byte"
        else
            fail "$clip ($lang) differs from expected transcript"
            diff <(cat "tests/expected/$clip.txt") <(cat "$TMP/$clip.out") | head -20 >&2 || true
        fi
        last_byte="$(tail -c 1 "$TMP/$clip.out" | od -An -tx1 | tr -d ' \n')"
        [ "$last_byte" != "0a" ] && pass "$clip has no trailing newline" || fail "$clip ends with newline"
    else
        fail "$clip app pipeline exited non-zero: $(cat "$TMP/$clip.err")"
    fi
done

echo "== Silence produces no output and exit 0"
to_raw silence
if "$BIN" --transcribe-raw "$TMP/silence.f32le" --lang en >"$TMP/silence.out" 2>"$TMP/silence.err"; then
    [ ! -s "$TMP/silence.out" ] && pass "silence yields empty transcript" || fail "silence produced output"
else
    fail "silence exited non-zero"
fi

echo "== Warm model reuse and single language-pack swap in one process"
if TINYTIRO_DEBUG=1 "$BIN" \
    --transcribe-raw "$TMP/en-short.f32le" --lang en \
    --transcribe-raw "$TMP/en-short.f32le" --lang en --repeat 2 \
    --transcribe-raw "$TMP/fr-typical.f32le" --lang fr \
    --transcribe-raw "$TMP/tr-typical.f32le" --lang tr \
    >"$TMP/switch.out" 2>"$TMP/switch.err"; then
    cmp -s "$TMP/switch.out" "tests/expected/tr-typical.txt" \
        && pass "multi-language sequence returns exact final TR transcript" \
        || fail "multi-language final transcript mismatch"
    grep -q "load #1, threads=4" "$TMP/switch.err" && pass "first model load is #1 with threads=4" || fail "load #1 missing"
    grep -q "load #2, threads=4" "$TMP/switch.err" && pass "French switch loads pack #2" || fail "load #2 missing"
    grep -q "load #3, threads=4" "$TMP/switch.err" && pass "Turkish switch loads pack #3" || fail "load #3 missing"
    [ "$(grep -c 'loaded .*\.tzf for' "$TMP/switch.err")" -eq 3 ] \
        && pass "exactly 3 loads total (EN reused warm; no reload)" \
        || fail "unexpected number of model loads: $(grep -c 'loaded .*\.tzf for' "$TMP/switch.err")"
    # Two unloads during language swaps plus one at shutdown.
    if [ "$(grep -c 'unloaded model pack for' "$TMP/switch.err")" -eq 3 ] \
        && grep -A1 'unloaded model pack for' "$TMP/switch.err" | grep -q 'loaded .*tzf' ; then
        pass "old pack freed before each language swap and on shutdown (never two loaded)"
    else
        fail "unexpected unload count/order: $(grep -c 'unloaded model pack for' "$TMP/switch.err") unloads"
    fi
    if grep -Eq "^(Good morning|As a quick|Bonjour|Merhaba)" "$TMP/switch.err"; then
        fail "debug log contains transcript text"
    else
        pass "debug log contains no transcript text"
    fi
else
    fail "language-switch run exited non-zero: $(cat "$TMP/switch.err")"
fi

echo "== Missing paragraph model is a setup error (not silently skipped)"
if mkdir -p "$TMP/empty-models" && cp "$M/en-ru-uk.tzf" "$M/silero_vad.onnx" "$TMP/empty-models/"; then
    if TINYTIRO_MODEL_DIR="$TMP/empty-models" "$BIN" --transcribe-raw "$TMP/en-short.f32le" --lang en \
        >"$TMP/nopara.out" 2>"$TMP/nopara.err"; then
        fail "missing tinypar.tpar was not reported as an error"
    else
        if grep -q "Paragraph model missing" "$TMP/nopara.err" && [ ! -s "$TMP/nopara.out" ]; then
            pass "missing tinypar.tpar fails with setup error and prints no transcript"
        else
            fail "missing tinypar.tpar error text unexpected: $(cat "$TMP/nopara.err")"
        fi
    fi
else
    fail "could not stage empty-models fixture"
fi

echo "== Language cycle shortcut (order, persistence, rapid-press coalescing, busy state, HUD config)"
if "$BIN" --selftest-language-cycle >"$TMP/cycle.out" 2>"$TMP/cycle.err"; then
    :
else
    fail "language cycle self-test exited non-zero: $(tail -3 "$TMP/cycle.err")"
fi
while IFS= read -r line; do
    case "$line" in
        "ok   "*) pass "language cycle: ${line#ok   }" ;;
        "FAIL "*) fail "language cycle: ${line#FAIL }" ;;
    esac
done < "$TMP/cycle.out"
if grep -q "language cycle self-test: all passed" "$TMP/cycle.out"; then
    pass "language cycle self-test summary: all passed"
else
    fail "language cycle self-test did not finish with all passed"
fi

echo "== Hotkey dispatch (two Carbon chords, no cross-fire, handler chain)"
if "$BIN" --selftest-hotkey-dispatch >"$TMP/hotkey.out" 2>"$TMP/hotkey.err"; then
    :
else
    fail "hotkey dispatch self-test exited non-zero: $(tail -3 "$TMP/hotkey.err")"
fi
while IFS= read -r line; do
    case "$line" in
        "ok   "*) pass "hotkey dispatch: ${line#ok   }" ;;
        "FAIL "*) fail "hotkey dispatch: ${line#FAIL }" ;;
    esac
done < "$TMP/hotkey.out"
if grep -q "hotkey dispatch self-test: all passed" "$TMP/hotkey.out"; then
    pass "hotkey dispatch self-test summary: all passed"
else
    fail "hotkey dispatch self-test did not finish with all passed"
fi

echo "== Unix domain socket IPC server (JSON + bare commands, duplicate bind, cleanup)"
if "$BIN" --selftest-ipc >"$TMP/ipc.out" 2>"$TMP/ipc.err"; then
    :
else
    fail "IPC self-test exited non-zero: $(tail -3 "$TMP/ipc.err")"
fi
while IFS= read -r line; do
    case "$line" in
        "ok   "*) pass "ipc: ${line#ok   }" ;;
        "FAIL "*) fail "ipc: ${line#FAIL }" ;;
    esac
done < "$TMP/ipc.out"
if grep -q "IPC self-test: all passed" "$TMP/ipc.out"; then
    pass "IPC self-test summary: all passed"
else
    fail "IPC self-test did not finish with all passed"
fi

echo "== Launch at Login is only changed by the user (build/test never enables it)"
if launchctl print "gui/$(id -u)" 2>/dev/null | grep -qi 'com\.kinemancy\.tinytiro'; then
    echo "note: LaunchServices registration exists (normal after opening the app); checking SMAppService login item"
fi
BTM_BEFORE="$(sfltool dumpbtm 2>/dev/null | grep -ci 'com\.kinemancy\.tinytiro' || true)"
"$BIN" --selftest-language-cycle >/dev/null 2>&1 || true
BTM_AFTER="$(sfltool dumpbtm 2>/dev/null | grep -ci 'com\.kinemancy\.tinytiro' || true)"
if [ "$BTM_BEFORE" = "$BTM_AFTER" ]; then
    pass "headless test run does not change Launch at Login registration ($BTM_AFTER matching BTM record(s))"
else
    fail "Launch at Login registration changed during headless test ($BTM_BEFORE -> $BTM_AFTER)"
fi
if ls "$HOME/Library/LaunchAgents"/com.kinemancy.tinytiro* >/dev/null 2>&1; then
    fail "legacy LaunchAgent plist exists (app uses SMAppService.mainApp only)"
else
    pass "no legacy LaunchAgent plist (Launch at Login only via SMAppService on user request)"
fi
if [ "$BTM_AFTER" -gt 0 ]; then
    echo "note: Launch at Login is currently enabled on this Mac (user setting, not set by build/test)"
else
    echo "note: Launch at Login is currently off (default)"
fi

echo
echo "App tests: $PASS passed, $FAIL failed"
[ "$FAIL" -eq 0 ]
