#!/bin/bash
# Tests for the `tinytiro` CLI over the shared Rust core.
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/.." && pwd)"
cd "$ROOT"

M="${TINYTIRO_MODEL_DIR:-${TINYASR_MODEL_DIR:-$HOME/.local/share/tinyasr/models}}"
if [ ! -d "$M" ] && [ -d "$HOME/Library/Application Support/TinyTiro/models" ]; then
    M="$HOME/Library/Application Support/TinyTiro/models"
fi
CLI="$ROOT/build/tinytiro"
TMP="$(mktemp -d "${TMPDIR:-/tmp}/tinytiro-cli-tests.XXXXXX")"
trap 'rm -rf "$TMP"' EXIT
export TINYTIRO_DATA_DIR="$TMP/data"
export TINYTIRO_MODEL_DIR="$M"
export TINYTIRO_NO_MIGRATE=1
unset TINYASR_MODEL_DIR || true

PASS=0
FAIL=0
pass() { PASS=$((PASS + 1)); echo "ok   $1"; }
fail() { FAIL=$((FAIL + 1)); echo "FAIL $1" >&2; }

[ -x "$CLI" ] || ./scripts/build-tinytiro.sh >/dev/null

echo "== Version and help"
"$CLI" --version | grep -q "TinyTiro 0.1.0-dev" \
    && pass "tinytiro --version reports TinyTiro 0.1.0-dev" || fail "version output unexpected"
"$CLI" --help | grep -q "transcribe" && pass "tinytiro --help documents commands" || fail "help missing transcribe"

echo "== Status and catalogue JSON"
"$CLI" status --json > "$TMP/status.json"
python3 - "$TMP/status.json" <<'PY'
import json, sys
d = json.load(open(sys.argv[1]))
assert d["state"]["config"]["schema"] == 1
assert d["state"]["config"]["active"] == ["en"]
assert d["state"]["config"]["current"] == "en"
assert d["catalog"]["manifest"]["schema"] == 1
assert len(d["catalog"]["packs"]) == 38
assert len(d["catalog"]["languages"]) == 94
assert len(d["catalog"]["shared"]) == 3
assert any(l["code"] == "tr" and l["native_name"] == "Türkçe" for l in d["catalog"]["languages"])
PY
pass "status --json has schema-1 config, 38 packs, 94 languages, 3 shared files"
"$CLI" packs --json > "$TMP/packs.json"
python3 - "$TMP/packs.json" <<'PY'
import json, sys
p = json.load(open(sys.argv[1]))["packs"]
assert len(p) == 38
by = {x["id"]: x for x in p}
assert by["fr-de"]["languages"] == ["fr", "de"]
assert by["en-ru-uk"]["status"] in ("installed", "missing", "corrupted", "downloading")
PY
pass "packs --json lists 38 packs with manifest languages"
grep -q "config.json" "$TMP/data/config.json" 2>/dev/null || [ -f "$TMP/data/config.json" ] \
    && pass "core wrote config.json in data dir" || fail "config.json missing"

echo "== Language active/current/cycle persistence"
"$CLI" language set-active en,fr > "$TMP/active.out"
[ "$(cat "$TMP/active.out")" = "en,fr" ] && pass "language set-active stores ordered active codes" || fail "set-active output unexpected"
[ "$("$CLI" language next)" = "fr" ] && pass "language next cycles en -> fr" || fail "first next wrong"
[ "$("$CLI" language next)" = "en" ] && pass "language next wraps fr -> en" || fail "second next wrong"
"$CLI" language set-current fr >/dev/null
"$CLI" language active --json > "$TMP/state.json"
python3 - "$TMP/state.json" <<'PY'
import json, sys
s = json.load(open(sys.argv[1]))
assert s["config"]["current"] == "fr"
assert [x["code"] for x in s["active"]] == ["en", "fr"]
assert s["config"]["schema"] == 1
PY
pass "language state persists current=fr with active en,fr"
if "$CLI" language set-active zz >/dev/null 2>"$TMP/bad.err"; then
    fail "unknown language code accepted"
else
    grep -q "unknown language code" "$TMP/bad.err" && pass "unknown language code rejected clearly" || fail "unexpected error: $(cat "$TMP/bad.err")"
fi

echo "== Transcription via core"
ffmpeg -v error -y -i tests/clips/en-typical.wav -f f32le -ac 1 -ar 16000 "$TMP/en-typical.f32le"
TINYTIRO_DEBUG=1 "$CLI" transcribe --raw "$TMP/en-typical.f32le" --lang en > "$TMP/en.out" 2> "$TMP/en.err"
cmp -s "$TMP/en.out" tests/expected/en-typical.txt \
    && pass "tinytiro transcribe --lang en matches expected transcript byte-for-byte" \
    || fail "transcript mismatch"
[ "$(tail -c 1 "$TMP/en.out" | od -An -tx1 | tr -d ' \n')" != "0a" ] \
    && pass "transcript has no trailing newline" || fail "transcript ends with newline"
grep -q "loaded .*\.tzf for 'en'" "$TMP/en.err" && pass "debug log reports warm model load" || fail "debug load line missing"
if grep -q "Good morning" "$TMP/en.err"; then fail "debug log leaked transcript text"; else pass "debug log contains no transcript text"; fi
if "$CLI" transcribe --raw "$TMP/en-typical.f32le" --lang en --repeat 0 >/dev/null 2>&1; then
    fail "--repeat 0 accepted"
else
    pass "--repeat rejects zero"
fi
if "$CLI" transcribe --raw "$TMP/en-typical.f32le" --lang en,fr >/dev/null 2>&1; then
    fail "language list accepted by transcribe (one explicit language required)"
else
    pass "transcribe rejects a language list (one explicit code)"
fi
if "$CLI" transcribe --raw "$TMP/en-typical.f32le" --lang zz >/dev/null 2>"$TMP/zz.err"; then
    fail "unknown language accepted by transcribe"
else
    grep -q "Unsupported language" "$TMP/zz.err" && pass "transcribe rejects unknown language" || fail "unexpected unknown-language error: $(cat "$TMP/zz.err")"
fi
ffmpeg -v error -y -i tests/clips/silence.wav -f f32le -ac 1 -ar 16000 "$TMP/silence.f32le"
"$CLI" transcribe --raw "$TMP/silence.f32le" --lang en > "$TMP/silence.out" 2> "$TMP/silence.err"
[ ! -s "$TMP/silence.out" ] && pass "silence yields empty transcript and exit 0" || fail "silence produced output"

echo "== Missing model and model list"
TINYTIRO_DATA_DIR="$TMP/empty-data" TINYTIRO_MODEL_DIR="$TMP/empty-models" TINYTIRO_NO_MIGRATE=1 \
    "$CLI" transcribe --raw "$TMP/en-typical.f32le" --lang en > "$TMP/missing.out" 2> "$TMP/missing.err" \
    && fail "missing pack did not error" || true
grep -q "missing or corrupt" "$TMP/missing.err" \
    && pass "missing pack reports missing/corrupt — reinstall" || fail "missing pack error unexpected: $(cat "$TMP/missing.err")"
[ ! -s "$TMP/missing.out" ] && pass "missing pack prints no transcript" || fail "missing pack printed output"
TINYTIRO_DATA_DIR="$TMP/empty-data" TINYTIRO_MODEL_DIR="$TMP/empty-models" TINYTIRO_NO_MIGRATE=1 \
    "$CLI" model list > "$TMP/model-list.out"
[ "$?" -eq 0 ] && grep -q "en-ru-uk.*missing" "$TMP/model-list.out" \
    && pass "model list reports missing packs" || fail "model list did not report missing pack"

echo "== IPC client commands (toggle/start/stop/next-language/status --ipc)"
SOCK="$TMP/tinytiro.sock"
python3 - "$SOCK" > "$TMP/ipc-server.log" 2>&1 <<'PY' &
import json, os, socket, sys
path = sys.argv[1]
if os.path.exists(path):
    os.unlink(path)
srv = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
srv.bind(path)
srv.listen(8)
state = "idle"
langs = ["en", "tr", "fr"]
idx = 0
print("READY", flush=True)
while True:
    conn, _ = srv.accept()
    data = b""
    while b"\n" not in data:
        chunk = conn.recv(4096)
        if not chunk:
            break
        data += chunk
    if not data:
        conn.close()
        continue
    req = json.loads(data.decode().strip())
    cmd = req["command"]
    if cmd == "toggle":
        state = "recording" if state == "idle" else "idle"
    elif cmd == "start":
        state = "recording"
    elif cmd == "stop":
        state = "idle"
    elif cmd == "next-language":
        idx = (idx + 1) % len(langs)
    elif cmd == "quit":
        resp = {"ok": True, "state": "quitting"}
        conn.sendall((json.dumps(resp) + "\n").encode())
        conn.close()
        break
    resp = {"ok": True, "state": state, "current_language": langs[idx]}
    conn.sendall((json.dumps(resp) + "\n").encode())
    conn.close()
srv.close()
PY
SRV_PID=$!
for _ in $(seq 1 40); do
    [ -S "$SOCK" ] && break
    sleep 0.05
done
[ -S "$SOCK" ] && pass "IPC test server listening" || fail "IPC test server did not bind socket"
[ "$("$CLI" toggle --socket "$SOCK")" = "recording (en)" ] \
    && pass "tinytiro toggle switches idle -> recording" || fail "toggle output unexpected"
[ "$("$CLI" stop --socket "$SOCK")" = "idle (en)" ] \
    && pass "tinytiro stop returns to idle" || fail "stop output unexpected"
[ "$("$CLI" start --socket "$SOCK")" = "recording (en)" ] \
    && pass "tinytiro start enters recording" || fail "start output unexpected"
[ "$("$CLI" next-language --socket "$SOCK")" = "recording (tr)" ] \
    && pass "tinytiro next-language advances en -> tr" || fail "next-language output unexpected"
"$CLI" status --ipc --json --socket "$SOCK" | python3 -c 'import json,sys; d=json.load(sys.stdin); assert d["ok"] and d["current_language"]=="tr" and d["state"]=="recording"' \
    && pass "tinytiro status --ipc --json returns live state" || fail "status --ipc --json unexpected"
"$CLI" quit --socket "$SOCK" >/dev/null \
    && pass "tinytiro quit stops IPC server" || fail "quit failed"
wait "$SRV_PID" || true
if "$CLI" toggle --socket "$TMP/nonexistent.sock" >/dev/null 2>&1; then
    fail "toggle succeeded with no running server"
else
    pass "tinytiro toggle fails cleanly when no instance is running"
fi

echo
echo "tinytiro CLI tests: $PASS passed, $FAIL failed"
[ "$FAIL" -eq 0 ]
