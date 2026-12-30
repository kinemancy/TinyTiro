# Verification checklist — Windows

Target: **Windows 10 1809+ / Windows 11 x64** (`apps/windows`, portable `.zip` before MSI/winget packaging).

## Tester environment (fill in)

- **Windows version & build:** *(e.g. Windows 11 24H2 build 26100)*
- **CPU model & SIMD:** *(confirm AVX2 support; check startup log)*
- **RAM / GPU / DPI scaling:** *(e.g. 16 GB, 150% scale, dual monitor?)*
- **Build artifact & SHA-256:** *(zip filename + hash)*
- **Tester / date:**

## Notes for unsigned tester builds

- Windows **SmartScreen** may warn ("Windows protected your PC") because tester zips are unsigned → click **More info → Run anyway**.
- Windows 11 hides new tray icons in the overflow flyout (`^`) by default → pin TinyTiro in **Settings → Personalization → Taskbar → Other system tray icons**.
- Microphone access requires **Settings → Privacy & security → Microphone → Let desktop apps access your microphone = On**.

## Per-item checklist

| # | Area | Steps | Expected | Result | Notes |
|---|---|---|---|---|---|
| 1 | Launch & CPU check | Extract zip, run `tinytiro-windows.exe` | Starts cleanly, no console error; logs CPU feature check + thread count | | |
| 2 | Tray icon & states | Observe tray icon (and Win11 overflow flyout) | Idle icon visible; menu opens; states switch idle → recording → transcribing → error | | |
| 3 | First-run onboarding | Launch with fresh `%LOCALAPPDATA%\TinyTiro` | Starts with English selected; **nothing downloads without confirmation**; shows mic privacy & Win11 tray hints | | |
| 4 | Pack download / cancel / retry | Start download, cancel mid-way, disconnect network + retry, then complete | Progress updates; `.partial` cleaned on cancel; clear offline error; SHA-256 verified on install | | |
| 5 | Calibration (`Detect from Voice…`) | Record 8–10 s in one language | Downloads `tinylid.bin` only on confirmation; shows top-3 + confidence; **never auto-adds/downloads**; manual fallback works | | |
| 6 | Hotkey registration & conflict | Verify defaults `Ctrl+Alt+Space` / `Ctrl+Alt+Shift+Space`; try setting `Alt+Space` and `Ctrl+Space` | Defaults register without conflict; `Alt+Space`/`Ctrl+Space` warn about system/IME conflicts; conflict state visible | | |
| 7 | Dictation — Notepad | Press toggle, speak ~5 s, press toggle | Exact verbatim text pasted, no trailing space/newline; clipboard retains transcript | | |
| 8 | Dictation — Browser | Text input + textarea (Chrome/Edge/Firefox) | Same exact paste + clipboard retention | | |
| 9 | Dictation — Office / editor | Word / VS Code | Same exact paste + clipboard retention | | |
| 10 | Dictation — Terminal / chat | Windows Terminal + Teams/Slack/Discord | Same exact paste + clipboard retention | | |
| 11 | Elevated (admin) window fallback | Focus an elevated Command Prompt / PowerShell, dictate | UIPI blocks `SendInput` → app does **not** elevate, keeps transcript on clipboard, shows notification | | |
| 12 | No-speech / short tap | Tap toggle twice `<0.3 s`, and record silence | No paste; clear "No speech detected" notification | | |
| 13 | Language cycling & HUD | Press `Ctrl+Alt+Shift+Space` with N=1, 2, 3, 6 | N=1 no-op; HUD topmost non-activating DPI-aware; dots up to 5, `2/6` at 6; ignored while recording/transcribing | | |
| 14 | Remove language & pack freeing | Add two langs in same pack (`fr` + `de`), remove one, then remove second | Pack kept while sibling active; deleted when last active lang removed | | |
| 15 | IPC (`tinytiro toggle`) | Run `tinytiro.exe toggle` while app is running | Toggles recording via named pipe `\\.\pipe\tinytiro` | | |
| 16 | Launch at Login | Confirm **off by default**; toggle on, reboot, confirm startup; toggle off | Adds/removes `HKCU\Software\Microsoft\Windows\CurrentVersion\Run` entry cleanly | | |
| 17 | Privacy / invariants | Check with `TINYTIRO_DEBUG=1` | No transcript text in logs; no history files on disk; only one warm pack loaded at a time | | |
| 18 | Uninstall / cleanup | Quit app, disable autostart, delete extracted folder + `%LOCALAPPDATA%\TinyTiro` | No leftover processes, autostart keys, or files | | |

## Known limitations (document any tester findings here)

- Elevated foreground windows cannot receive synthetic `SendInput` Ctrl+V from a non-elevated app (UIPI). Clipboard always retains the transcript.
- `Alt+Space` (system window menu) and `Ctrl+Space` (IME toggle) are avoided as defaults.
