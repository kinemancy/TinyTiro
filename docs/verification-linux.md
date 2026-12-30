# Verification checklist — Linux (X11 full, Wayland documented)

Target: **Ubuntu 24.04 x86_64** (baseline glibc/CPU check), **AppImage + `.deb`**.

## Environment (fill in)

- **Distro & version:** *(e.g. Ubuntu 24.04 LTS / Fedora 41)*
- **Desktop environment:** *(GNOME / KDE / i3 / Sway)*
- **Session type:** `X11` / `Wayland` (`echo $XDG_SESSION_TYPE`)
- **CPU model & SIMD:** *(confirm AVX2 / baseline)*
- **Build artifact & SHA-256:**
- **Tester / date:**

## X11 checklist (first-class support)

| # | Area | Steps | Expected | Result | Notes |
|---|---|---|---|---|---|
| 1 | Launch & session detection | Run `tinytiro-linux` in X11 session | Detects `SessionType::X11`; registers X11 backend | | |
| 2 | Global hotkeys (`XGrabKey`) | Press `Ctrl+Alt+Space` and `Ctrl+Alt+Shift+Space` | Toggle dictation and cycle languages from any app; conflict reported cleanly | | |
| 3 | Paste (`XTest` Ctrl+V) | Transcribe into terminal (Shift+Ctrl+V note), editor, browser, chat | Text placed on clipboard (retained) and Ctrl+V synthesized | | |
| 4 | HUD overlay | Cycle languages with N=1, 2, 3, 6 | Override-redirect overlay appears bottom-center without stealing focus; dots ≤5, `2/6` >5 | | |
| 5 | Tray (SNI / `ksni`) | Observe tray icon and menu | Idle/recording/transcribing/error states; GNOME without AppIndicator falls back cleanly to window + IPC | | |
| 6 | Pack download / cancel / retry | Onboarding + Manage Languages | Progress, cancel cleans `.partial`, offline retry, SHA-256 verify | | |
| 7 | Calibration (`Detect from Voice…`) | Record 8–10 s | Top-3 candidates + confidence, never auto-adds/downloads | | |
| 8 | Audio capture (`cpal`) | PipeWire / Pulse / ALSA default input | Captures 16 kHz mono f32 in memory; `<0.3 s` / silence yields no-speech notification | | |
| 9 | Autostart | Confirm **off by default**; toggle on/off | Writes/removes `~/.config/autostart/tinytiro.desktop` | | |
| 10 | IPC (`tinytiro toggle`) | Send command over `$XDG_RUNTIME_DIR/tinytiro.sock` | Toggles running instance | | |
| 11 | Packaging | Install `.deb` and run `.AppImage` | Both launch cleanly with `LICENSE`, `LICENSE-tinyasr`, `NOTICE` | | |

## Wayland checklist (documented limitations)

Normal Wayland apps cannot grab arbitrary global shortcuts or synthesize input into other apps. TinyTiro uses the DE-shortcut + IPC + clipboard/notification workflow:

| # | Area | Steps | Expected | Result | Notes |
|---|---|---|---|---|---|
| 1 | Session detection | Run in Wayland session (`echo $XDG_SESSION_TYPE` = `wayland`) | Detects `SessionType::Wayland`; logs/shows Wayland mode guidance | | |
| 2 | DE shortcut binding | Bind a DE shortcut (GNOME Settings / KDE Shortcuts) to `tinytiro toggle` | Pressing shortcut toggles recording in the running instance via `$XDG_RUNTIME_DIR/tinytiro.sock` | | |
| 3 | Clipboard + notification | Speak ~5 s and stop via shortcut | Transcript written to clipboard; notification says **"Transcript on clipboard — press Ctrl+V"** | | |
| 4 | Tray / fallback | Check SNI tray (KDE works natively; GNOME needs AppIndicator ext.) | Tray shown where supported; otherwise main window + IPC remain usable | | |
| 5 | Pack download & calibration | Same as X11 #6–#7 | Identical behavior via `tinytiro-core` | | |
| 6 | Privacy / invariants | Run with `TINYTIRO_DEBUG=1` | No transcript text in logs; no history files; one warm pack | | |

## Documented Wayland limitations

- No automatic global hotkey grabbing — user binds a desktop-environment shortcut to `tinytiro toggle` (and optionally `tinytiro next-language`).
- No synthetic `Ctrl+V` paste into other windows — transcript is copied to the clipboard with a notification to press `Ctrl+V`.
- `xdg-desktop-portal` GlobalShortcuts / RemoteDesktop integration is not implemented yet.
- No Flatpak packaging yet (sandbox conflicts with global hotkeys/paste).
