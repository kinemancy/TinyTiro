# TinyTiro

**Local, private, hotkey dictation that stays out of your way.**

TinyTiro records a short thought, transcribes it locally with [tinyasr](https://github.com/dkaraush/tinyasr), and puts the exact text on your clipboard and at your cursor. No account, no cloud, no transcript history, and no LLM cleanup.

Named after Marcus Tullius Tiro, Cicero’s secretary, known for taking dictation as part of his duties; and TinyASR.

<p>
<a href="https://github.com/kinemancy/TinyTiro/releases/latest/download/TinyTiro-macOS.zip"><img alt="Download sample build for macOS" src="https://img.shields.io/badge/Download%20for%20macOS-sample%20build-000000?style=for-the-badge&amp;logo=apple&amp;logoColor=white"></a>
<a href="https://github.com/kinemancy/TinyTiro/releases/latest/download/TinyTiro-Windows.zip"><img alt="Download sample build for Windows" src="https://img.shields.io/badge/Download%20for%20Windows-sample%20build-000000?style=for-the-badge&amp;logo=windows&amp;logoColor=white"></a>
<a href="https://github.com/kinemancy/TinyTiro/releases/latest/download/TinyTiro-Linux.tar.gz"><img alt="Download sample build for Linux" src="https://img.shields.io/badge/Download%20for%20Linux-sample%20build-000000?style=for-the-badge&amp;logo=linux&amp;logoColor=white"></a>
</p>


## Features

- **One shortcut to dictate.** Press `⌥Space` (macOS) or `Ctrl+Alt+Space` (Windows/Linux) to start recording and press it again to stop. The verbatim transcript is placed on the clipboard and pasted into the active app, with no added trailing space or newline.
- **Cycle languages without opening a window.** Press `⌥⇧Space` (or `Ctrl+Alt+Shift+Space`) while idle to cycle your active languages. A brief HUD shows the language code, native name, and position; rapid presses coalesce so intermediate models never load.
- **94 languages, 38 compact packs.** Search by English or native name (including CJK, RTL, and Ethiopic scripts), expand dialect and script variants, and see when another language is already included in the same pack at **0 MB extra**. Removing a language frees its pack only when no other active language needs it.
- **Explicit, verified downloads.** Packs are downloaded only when you confirm, checked with SHA-256, probed for their expected languages, and installed atomically. Downloads can be cancelled and retried, and corrupt packs can be repaired.
- **Voice-based language setup.** Not sure which code to pick? **Detect from Voice…** records 8–10 seconds in memory, ranks the top three language candidates with confidence, and waits for your confirmation. The calibration model is downloaded on demand and freed afterward; it is never used during dictation.
- **Local and private by design.** Recognition runs entirely on your machine through tinyasr. Audio is kept in memory, transcripts are never written to history or logs, and only one language pack stays warm at a time. There is no Electron shell, web UI, or network call during dictation.
- **Small and fast.** About 48 MiB idle after launch and roughly 95 MiB warm after a 5-second utterance on Apple silicon; decoding runs well faster than real time. Exact numbers and methodology are in [`docs/measurements.md`](docs/measurements.md).
- **Exact text, with paragraphs.** tinyasr's punctuation and paragraph model are preserved verbatim; transcript joining follows one shared rule across every platform and the CLI.
- **Starts in English.** Fresh installs select English only and download nothing until you confirm. Add any other languages you need in onboarding or **Manage Languages…**.

## Platform availability

| Platform | Availability | Notes |
| --- | --- | --- |
| **macOS 14+** | Sample build via GitHub Releases | Apple silicon (`arm64`) sample package from `scripts/package-macos.sh`; ad-hoc signed and not notarized. First launch may require right-click **Open**. |
| **Windows 10/11 x64** | Sample build via GitHub Releases | Portable unsigned `TinyTiro-Windows.zip` built and packaged in Windows CI (`tinytiro-windows.exe` + `tinytiro.exe`). No installer yet; native runtime verification checklist still in progress. |
| **Linux (X11 / Wayland)** | Sample build via GitHub Releases | `TinyTiro-Linux.tar.gz` built and packaged in Ubuntu 24.04 CI, plus a `tinytiro_0.1.0-dev_amd64.deb` artifact. X11 supports global hotkeys and paste; Wayland uses a desktop shortcut plus clipboard/notification workflow. Native runtime verification checklist still in progress. |

> No GitHub Release has been published from this commit yet. Linux and Windows CI builds check out and produce sample packages on every code change; publishing a GitHub Release attaches those packages to the release automatically. See [Publishing sample builds](#publishing-sample-builds).

## Screenshots

| First-run onboarding | Manage Languages |
| --- | --- |
| ![TinyTiro onboarding with English selected and language downloads](docs/screenshots/languages-onboarding.png) | ![TinyTiro Manage Languages showing active English, French, and German sharing packs](docs/screenshots/languages-installed.png) |

![Detect Language from Voice calibration sheet](docs/screenshots/calibration.png)

<details>
<summary>Dark Mode screenshot</summary>

![TinyTiro Manage Languages in Dark Mode](docs/screenshots/languages-dark.png)

</details>

## Quick start

### macOS

1. Download the sample build from the **Download for macOS** button above, unzip it, and move `TinyTiro.app` to `/Applications` (or `~/Applications`).
2. Open the app. Because the sample build is ad-hoc signed, the first launch may need **right-click → Open**, or **System Settings → Privacy & Security → Open Anyway**.
3. Onboarding opens with **English** selected and no packs downloaded. Click **Download** next to the current language (shared models arrive with the first pack), or add another language and download its pack. Grant permissions when prompted.
4. Click into any text field, press `⌥Space`, speak, and press `⌥Space` again. The exact transcript is pasted and left on the clipboard.
5. Use `⌥⇧Space` while idle to cycle active languages, or open **Manage Languages…** from the menu bar item to add, reorder, remove, repair, or calibrate languages. **Launch at Login** is off unless you turn it on.

### Windows

1. Download `TinyTiro-Windows.zip` from the **Download for Windows** button above and extract it. Because the sample build is unsigned, SmartScreen may show a warning: choose **More info → Run anyway**. No installer or administrator rights are required.
2. Run `tinytiro-windows.exe`. Onboarding starts with **English** selected and downloads nothing until you confirm. Enable microphone access in **Settings → Privacy & security → Microphone → Let desktop apps access your microphone** if prompted.
3. Click into a text field, press `Ctrl+Alt+Space`, speak, and press `Ctrl+Alt+Space` again. The exact transcript is pasted and left on the clipboard. Use `Ctrl+Alt+Shift+Space` while idle to cycle languages; run `tinytiro.exe toggle` from the extracted folder to toggle via IPC.

### Linux

1. Download `TinyTiro-Linux.tar.gz` from the **Download for Linux** button above and extract it (`tar -xzf TinyTiro-Linux.tar.gz`), or install the `.deb` artifact from the release or CI run.
2. Run `./TinyTiro-Linux/tinytiro-linux`. Onboarding starts with **English** selected and downloads nothing until you confirm.
3. **X11:** press `Ctrl+Alt+Space` to dictate and `Ctrl+Alt+Shift+Space` to cycle languages. **Wayland:** bind a desktop shortcut to `tinytiro toggle`; the transcript is copied to the clipboard with a notification to press `Ctrl+V`. See the [Linux verification checklist](docs/verification-linux.md) for session details and packaging notes.

## Required permissions

| Platform | Permission | Why it is needed |
| --- | --- | --- |
| **macOS** | **Microphone** | Records your voice for local transcription. Prompted on first dictation; manage in **System Settings → Privacy & Security → Microphone**. |
| **macOS** | **Accessibility** | Lets TinyTiro paste the transcript into the active app with a synthesized `⌘V`. Without it, the transcript stays on your clipboard. Manage in **System Settings → Privacy & Security → Accessibility**. |
| **macOS** | **Notifications** (recommended) | Shows no-speech, missing-pack, setup-error, and other status messages. |
| **macOS** | **Launch at Login** (optional) | Registers TinyTiro with `SMAppService` only when you toggle it on. Off by default. |
| **Windows** | **Microphone access** | Enable **Settings → Privacy & security → Microphone → Let desktop apps access your microphone**. No administrator rights are required. Elevated windows cannot receive simulated paste; the transcript stays on the clipboard. |
| **Linux X11** | **Microphone**, **X11 input** | Captures audio through PipeWire/PulseAudio/ALSA and uses X11 global hotkeys (`XGrabKey`) and synthetic `Ctrl+V` (`XTest`). |
| **Linux Wayland** | **Microphone**, **desktop shortcut**, **notifications** | Bind a desktop shortcut to `tinytiro toggle`. Wayland does not allow global key grabs or synthetic paste, so the transcript is copied to the clipboard with a notification to press `Ctrl+V`. |

Network access is used only when you download or repair a language pack or the optional calibration model; model URLs point to a pinned tinyasr commit on GitHub.

## How it works

- **Shared Rust core (`core/`, crate `tinytiro-core`):** catalogue and manifest loading, model store (download, SHA-256 verification, probing, atomic install, cancel/retry, remove), schema-1 JSON config, active-language cycle and ordering, warm tinyasr session management, transcript joining through `shared/tinyasr_join.c`, setup-only `tinylid` calibration, and verified reuse of an existing `~/.local/share/tinyasr/models/` cache on first launch. Exposes a C ABI in `core/include/tinytiro_core.h`.
- **macOS shell (`apps/macos/`):** native Swift/AppKit menu-bar app (`com.kinemancy.tinytiro`, macOS 14+) over the core C ABI. Carbon global hotkeys, `AVAudioEngine` capture (16 kHz mono float32 in memory), `CGEvent` paste, `UNUserNotificationCenter`, and `SMAppService`. The interface follows the tokenized design system in [`DESIGN.md`](DESIGN.md).
- **CLI (`cli/`):** the `tinytiro` command over `tinytiro-core` (`status`, `packs`, `language`, `model`, `transcribe`, IPC commands), plus the C probe harness `cli/tinyasr-cli.c`.
- **Windows and Linux shells (`apps/windows/`, `apps/linux/`):** Rust shells sharing `apps/desktop` logic and the Slint interface in `apps/desktop/ui/`. Both build and package in CI as sample builds; native platform runtime verification is still being completed.

### Languages, packs, and calibration

1. **Language group** (`catalog/languages.json`): 73 curated primary groups across 94 language codes with English and native names. Dialects and scripts stay under **Variants (N) ▾**.
2. **Language code**: the exact code tinyasr accepts (for example `en`, `tr`, `fr`, `zh-Hans`, `ar-EG`, `sr_latn`). It is always stored and passed explicitly.
3. **Pack**: a downloadable `.tzf` archive (38 packs in `catalog/manifest.json`). Enabling a language downloads its pack once; sibling languages in that pack then cost **0 MB extra** and are never enabled automatically. Removing a language deletes the pack only when no active language still uses it.

**Voice calibration** runs only during setup. Pick **Detect from Voice…** in onboarding or **Manage Languages…**, record 8–10 seconds in memory, review the top three language candidates with confidence, and confirm or choose manually. Nothing is added or downloaded until you confirm, and calibration audio is discarded.

### Data directories and environment overrides

| Platform | Data directory | Models directory |
| --- | --- | --- |
| macOS | `~/Library/Application Support/TinyTiro/` | `~/Library/Application Support/TinyTiro/models/` |
| Windows | `%LOCALAPPDATA%\TinyTiro\` | `%LOCALAPPDATA%\TinyTiro\models\` |
| Linux | `$XDG_DATA_HOME/tinytiro/` (`~/.local/share/tinytiro/`) | `…/tinytiro/models/` |

`config.json` (schema 1) lives beside `models/`:

```json
{
  "schema": 1,
  "active": ["en"],
  "current": "en",
  "hotkey_toggle": "Option+Space",
  "hotkey_next": "Option+Shift+Space",
  "sounds": true,
  "launch_at_login": false
}
```

Environment overrides for development and testing:

- `TINYTIRO_DATA_DIR` — override the data directory (`config.json` and `models/`).
- `TINYTIRO_MODEL_DIR` — override only the models directory (compatibility alias `TINYASR_MODEL_DIR` is also accepted).
- `TINYTIRO_MANIFEST` — override the `catalog/manifest.json` path (for example a local `file://` base URL for offline tests).
- `TINYTIRO_DEBUG=1` — log timings, counts, and load events to stderr. Transcript text is never logged.
- `TINYTIRO_NO_MIGRATE=1` — disable one-time reuse of verified models from `~/.local/share/tinyasr/models/`.

## CLI

```bash
# Status and catalogue
build/tinytiro status --json
build/tinytiro packs --json
build/tinytiro model list

# Manage active languages
build/tinytiro language set-active en,fr
build/tinytiro language next

# Transcribe raw 16 kHz mono float32 LE samples
ffmpeg -v error -i tests/clips/en-typical.wav -f f32le -ac 1 -ar 16000 - \
  | build/tinytiro transcribe --lang en
```

Headless app self-tests and transcription:

```bash
build/TinyTiro.app/Contents/MacOS/TinyTiro --selftest-language-cycle
build/TinyTiro.app/Contents/MacOS/TinyTiro --selftest-hotkey-dispatch
build/TinyTiro.app/Contents/MacOS/TinyTiro --transcribe-raw <file.f32le> --lang en
```

## Build from source

### macOS 14+

Requirements: Xcode or Command Line Tools (`swiftc`, `clang`), Rust/Cargo, Python 3, and `ffmpeg` for tests.

```bash
./scripts/build-tinyasr.sh      # clone pinned tinyasr and build libtinyasr.a (c-api)
./scripts/build-cli.sh          # build/tinyasr-cli (C probe harness)
./scripts/build-tinytiro.sh     # build/tinytiro (Rust CLI over core)
./scripts/build-app.sh          # build/TinyTiro.app, sign, and install to ~/Applications
./scripts/fetch-models.sh       # optional: pre-fetch en-ru-uk, fr-de, tr-az + shared models
./catalog/generate.sh --check   # validate manifest ↔ tinyasr ↔ languages.json
```

`build-app.sh` compiles directly to `build/TinyTiro.app/Contents/MacOS/TinyTiro`, signs with the first `Apple Development` identity it finds or ad-hoc (`CODESIGN_IDENTITY=...`), and installs to `~/Applications/TinyTiro.app` unless `SKIP_INSTALL=1` is set. `LICENSE`, `LICENSE-tinyasr`, and `NOTICE.txt` are copied into the app bundle.

### Windows 10/11 x64

Requirements: Rust with the MSVC toolchain, Visual Studio C++ build tools, Git Bash (used by `build-tinyasr.sh`), and PowerShell.

```bash
./scripts/build-tinyasr.sh
cargo build --release -p tinytiro-cli
cargo build --release --manifest-path apps/windows/Cargo.toml
pwsh -NoProfile -ExecutionPolicy Bypass -File ./scripts/package-windows.ps1
```

This produces `build/TinyTiro-Windows.zip`. The Windows CI job runs the same build and package steps on `windows-latest` and uploads the zip as a workflow artifact.

### Linux (X11 / Wayland)

Requirements on Ubuntu 24.04: Rust, `pkg-config`, and the Slint/audio/X11 build dependencies:

```bash
sudo apt-get install -y \
  pkg-config libasound2-dev libdbus-1-dev \
  libfontconfig1-dev libfreetype-dev \
  libx11-dev libxcb-shape0-dev libxcb-xfixes0-dev libxkbcommon-dev \
  libxtst-dev
./scripts/build-tinyasr.sh
cargo build --release -p tinytiro-cli
cargo build --release --manifest-path apps/linux/Cargo.toml
./scripts/package-linux.sh
```

This produces `build/TinyTiro-Linux.tar.gz` and `build/tinytiro_0.1.0-dev_amd64.deb`. The Linux CI job runs the same build and package steps on `ubuntu-24.04` and uploads both as workflow artifacts.

### Tests

```bash
cargo test --workspace    # 23 Rust tests: 9 core + 14 desktop shared logic
./tests/run-all.sh        # 114 checks: tinyasr-cli (19) + TinyTiro.app (66) + tinytiro CLI (29)
```

Automated checks cover everything that does not need live permissions or a physical GUI session. Manual verification steps are in [`docs/verification.md`](docs/verification.md); platform checklists for the Windows and Linux sample shells are in [`docs/verification-windows.md`](docs/verification-windows.md) and [`docs/verification-linux.md`](docs/verification-linux.md).

## Publishing sample builds

Sample builds are distributed as GitHub Releases assets so the download buttons above resolve via `releases/latest/download/...`. `.github/workflows/ci.yml` builds and packages Linux and Windows sample binaries on every code change and uploads them as workflow artifacts (`TinyTiro-Windows`, `TinyTiro-Linux`).

When a GitHub Release is published, `.github/workflows/release.yml` rebuilds and attaches these assets to it:

- `TinyTiro-Windows.zip`
- `TinyTiro-Linux.tar.gz`
- `tinytiro_0.1.0-dev_amd64.deb`

The macOS sample is still built and uploaded locally. Build a clean, ad-hoc signed app (so no personal signing certificate is included), package it, and publish a pre-release:

```bash
CODESIGN_IDENTITY=- SKIP_INSTALL=1 ./scripts/build-app.sh
./scripts/package-macos.sh
gh release create v0.1.0-macos-sample build/TinyTiro-macOS.zip \
  --prerelease \
  --title "TinyTiro 0.1.0 macOS sample build" \
  --notes "Apple silicon sample build for macOS 14+. Ad-hoc signed and not notarized; right-click Open on first launch."
```

Or use the GitHub web interface: **Releases → Draft a new release**, create the tag (for example `v0.1.0-macos-sample`), mark it **Set as a pre-release**, attach `build/TinyTiro-macOS.zip`, and publish. Once published, the release workflow attaches the Windows and Linux assets automatically; you can also attach those manually from the CI workflow artifacts. Asset names must match the download button links. Never commit built packages; `build/` is ignored.

## Current build status

As of **2026-12-30**:

| Area | Status |
| --- | --- |
| macOS app (Swift/AppKit) | Builds, signs, and passes headless pipeline, hotkey, IPC, and language-cycle self-tests. Live fresh-account verification of Microphone/Accessibility grants, physical hotkeys, paste into other apps, and VoiceOver/Increased Contrast/Reduce Motion is still recommended before a broader release. |
| Shared Rust core and CLI | Automated tests passing (`cargo test --workspace`: 23; `./tests/run-all.sh`: 114). Manifest and catalogue check passes for 38 packs / 94 languages / 3 shared files. |
| macOS sample packaging | `scripts/package-macos.sh` verified to produce `build/TinyTiro-macOS.zip`; macOS release upload is manual. |
| CI release packaging | Linux and Windows CI builds check out and produce sample packages (`TinyTiro-Linux.tar.gz`, `tinytiro_0.1.0-dev_amd64.deb`, `TinyTiro-Windows.zip`) as workflow artifacts; publishing a release attaches them automatically. |
| Windows shell | Release build and portable zip packaging run in CI; native permissions, hotkey, paste, and runtime verification remain on the [Windows checklist](docs/verification-windows.md). |
| Linux shell | Release build and package generation run in CI; X11 and Wayland flows are implemented in source, with native runtime verification remaining on the [Linux checklist](docs/verification-linux.md). |

## Design and licensing

- UI changes follow [`AGENTS.md`](AGENTS.md), [`DESIGN.md`](DESIGN.md), and tokens in [`design/tokens.json`](design/tokens.json) / [`design/TinyTiroTokens.swift`](design/TinyTiroTokens.swift).
- TinyTiro is licensed under the **Apache License 2.0**. See [`LICENSE`](LICENSE) and [`NOTICE`](NOTICE).
- Upstream [tinyasr](https://github.com/dkaraush/tinyasr) is pinned at commit `c2e03f26442ab2e4b9e14c3919a85eede2f86d84` and licensed under the **Apache License 2.0**. See [`LICENSE-tinyasr`](LICENSE-tinyasr).
- Third-party acknowledgements: tinyasr models were trained primarily on YODAS v3 (ESPnet, CC BY 3.0); voice activity detection uses Silero VAD (MIT).
