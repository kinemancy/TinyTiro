# Verification checklist and trial steps (macOS)

Last automated run: **2026-12-30** on Apple silicon macOS 27.3.1, against
`build/TinyTiro.app` (bundle ID **`com.kinemancy.tinytiro`**, version `0.1.0-dev`).

Status legend:
- **PASS** = verified automatically or by offscreen snapshot in this environment.
- **MANUAL** = implemented and code-verified, but needs a live GUI session with TCC permissions (this agent environment has no screen-recording/Accessibility trust, and microphone authorization is `notDetermined`).

## Automated test results (2026-12-30)

| Suite | Result | Coverage |
|---|---|---|
| `tests/run-cli-tests.sh` (`tinyasr-cli`) | **PASS** — 19/19 | Join unit tests (19 assertions), EN-short/typical/long + FR + TR byte-for-byte with no trailing newline, paragraph breaks in long EN, silence/very-short empty output, pack language probes, `tinylid.bin` absent from model cache |
| `tests/run-app-tests.sh` (`TinyTiro.app`) | **PASS** — 66/66 | Bundle ID `com.kinemancy.tinytiro`, `LSUIElement`, mic usage string, min macOS 14, codesign validity, no Electron/ffmpeg linkage, 5 clips match `tinyasr-cli` byte-for-byte, silence empty, warm reuse (3 loads for EN×2 → FR → TR), unload-before-load ordering, debug log has no transcript text, missing `tinypar.tpar` setup error, language-cycle selftest (English default, N=1/2/3/4/6 HUD & cycle, persistence, active-list fallback on remove, 5→1 rapid-press coalescing, busy-state ignoring, HUD caption/position/flags/frame), two-hotkey Carbon dispatch (no cross-fire, handler chain), Unix socket IPC server, Launch at Login untouched, no legacy LaunchAgent |
| `tests/run-tinytiro-cli-tests.sh` (`build/tinytiro`) | **PASS** — 29/29 | `--version`/`--help`, `status --json` (schema 1, 38 packs, 94 languages, 3 shared), `packs --json`, `config.json` creation with English default, `language set-active` / `next` / wrap / persistence / unknown-code rejection, `transcribe --lang en` exact match, debug log has no transcript text, `--repeat` validation, multi-lang list rejection, silence empty, missing-pack repair message & exit, IPC client commands |
| `cargo test --workspace` | **PASS** — 23/23 | `tinytiro-core` 9/9 (`join_rule_via_shared_c`, `manifest_and_catalogue_validate`, `config_roundtrip_and_variable_n_cycle`, `pack_sharing_removal_and_corrupt_detection`, `missing_shared_files_are_reported_clearly`, `migration_reuses_verified_old_cache_and_keeps_english_default`, `install_pipeline_progress_verify_cancel_and_corrupt`, `calibration_group_aggregation_with_mocked_vectors`, `calibration_real_tinylid_clips_and_crosscheck`); `tinytiro-desktop` 14/14 |
| `./catalog/generate.sh --check` | **PASS** | 38 packs / 94 language codes / 3 shared files verified against `languages.json` and `tinyasr_lang()` |
| Offscreen UI snapshot harness | **PASS** | Rendered `docs/screenshots/languages-onboarding.png` (864×720), `languages-installed.png` (864×720, shared `fr-de` pack), `languages-dark.png` (864×720), `calibration.png` (560×287), and narrow-width 768×720 captures: constrained width, wrapping sibling hints with tooltips, `0 MB` zero-byte display, CJK/RTL/Ethiopic rendering, button titles, footer copy |
| GUI launch sanity | **PASS** | Launched `build/TinyTiro.app` with isolated `TINYTIRO_DATA_DIR`, local `TINYTIRO_MANIFEST`, `TINYTIRO_NO_MIGRATE=1`: core initialized with English active, both Carbon hotkeys registered, onboarding opened with the English default, process stayed alive |

Total automated checks: **137 passed, 0 failed** (114 shell checks + 23 Rust tests).

## Feature checklist (macOS)

| Item | Status | Notes |
|---|---|---|
| Shared Rust core owns catalog, manifest, store, config v1, warm session, join, calibration | **PASS** | 9 core tests + 14 desktop tests + 66 app tests + 29 CLI tests |
| Full manifest (38 packs, 94 codes, 3 shared) + 73 curated groups | **PASS** | `catalog/generate.sh --check` |
| Onboarding starts with English selected and downloads nothing without confirmation | **PASS** (code + launch) / **MANUAL** live | Verify on clean `TINYTIRO_DATA_DIR` |
| Searchable pack-grouped Manage Languages window (English + native names, RTL/CJK, variants expander, sibling hints, disk usage) | **PASS** (snapshot) / **MANUAL** interaction | Check typing in search, expanding Arabic/Chinese variants, tooltips |
| Pack install progress, cancel, retry, SHA-256 verification, corrupt-pack detection | **PASS** (core test) / **MANUAL** live UI | Test cancel mid-download, offline error + retry, live progress bar |
| Reorder active list (cycle order) + remove frees pack only when unused | **PASS** (logic + core test) / **MANUAL** live UI | Add 2 languages in same pack (e.g. `fr` + `de`), remove one (pack kept), remove both (pack deleted) |
| Calibration sheet (`Detect from Voice…`): record → top-3 + confidence → confirm → download | **PASS** (core 6 clips + snapshot) / **MANUAL** live mic | Confirm `tinylid.bin` downloads on demand if missing; nothing auto-adds/auto-downloads; cancel discards audio |
| N-aware HUD & menu (dots up to 5, `2/6` beyond; N=1 cycle is no-op; debounce preserved) | **PASS** (selftest) / **MANUAL** live | Test with 1, 2, 3, 4, and 6 active languages |
| Missing-pack repair path | **PASS** (core + CLI test) / **MANUAL** live | Delete an active `.tzf` file and dictate → clear repair message |
| Reuse of verified packs from an existing `~/.local/share/tinyasr/models` cache | **PASS** (core test) / **MANUAL** live | Check first launch without `TINYTIRO_NO_MIGRATE=1` |
| Hotkey visibility (Mac defaults `⌥Space` / `⌥⇧Space`) & no cross-fire | **PASS** (selftest + launch) / **MANUAL** live | Confirm both physical chords across apps |
| Global invariants (exact transcript, tinypar, clipboard kept, 0.3 s min, one warm pack, no transcript in debug log, Launch at Login off by default) | **PASS** (automated) / **MANUAL** live | Re-verify after TCC grant |

## Live trial checklist (user)

1. **Clean first run (optional test):** run with a fresh data dir (`TINYTIRO_DATA_DIR=/tmp/tt-trial TINYTIRO_NO_MIGRATE=1 open -n ~/Applications/TinyTiro.app`). Confirm **Welcome to TinyTiro** opens with **English** selected and nothing downloaded.
2. **Normal launch / migration:** `open ~/Applications/TinyTiro.app`. Confirm packs already present in `~/.local/share/tinyasr/models/` are reused into `~/Library/Application Support/TinyTiro/models/` and English remains the default active language.
3. **Permissions:** grant **Microphone**, **Accessibility**, and **Notifications** for `TinyTiro.app` (`com.kinemancy.tinytiro`).
4. **Download & Manage Languages:**
   - Open **Manage Languages…**.
   - Search by English and native names (e.g. `Turkish`, `Türkçe`, `Arabic`, `日本語`).
   - Expand **Variants (N) ▾** on a multi-variant language (e.g. Arabic, Chinese).
   - Start a download and verify progress, **Cancel**, and retry/offline messaging.
   - Verify sibling-pack hint shows **"Also includes … — 0 MB extra"**.
   - Add two languages sharing a pack (e.g. `fr` and `de`); remove one and verify the pack stays; remove the second and verify the pack is deleted and disk usage drops.
5. **Calibration (`Detect from Voice…`):**
   - Click **Detect from Voice…**. If `tinylid.bin` / `silero_vad.onnx` are missing, verify the **Download Calibration Model** prompt appears first.
   - Record 8–10 s of natural speech in one language. Confirm top-3 candidates + confidence appear, nothing is added or downloaded until you click confirm, and cancelling discards audio.
   - Try a close pair (e.g. Turkish vs Azerbaijani) or short clip to verify low-confidence / manual picker fallback.
6. **Dictation & paste targets:** press **⌥Space** in Terminal, TextEdit, VS Code, browser, Notes, and chat. Confirm verbatim text with no trailing space/newline and transcript left on clipboard.
7. **Language cycling & HUD:** press **⌥⇧Space** while idle with 1, 2, 3, 4, and 6 active languages. Verify no-op at N=1, dots up to N=5, `2/6` at N=6, full-screen/secondary display placement, tick respects feedback-sound toggle, rapid presses coalesce, and recording/transcribing ignores cycling.
8. **Edge cases:**
   - `<0.3 s` tap and silence → no paste, "No speech detected" notification.
   - Long 30 s+ dictation → paragraphs appear (`tinypar`), no trailing newline.
   - Password field / `sudo -v` secure input → no paste, clipboard retains transcript, notification explains why.
   - Delete an active `.tzf` pack → dictation reports missing/corrupt pack and offers reinstall.
   - Default mic switch mid-recording → finalizes cleanly.
9. **No leftover files/processes:** `pgrep -lf TinyTiro` shows only the app process; `TINYTIRO_DEBUG=1` logs contain no transcript text; no transcript history files exist.
10. **Launch at Login:** verify it is off by default; enable only if desired, reboot, and confirm menu-bar start with lazy model load.
