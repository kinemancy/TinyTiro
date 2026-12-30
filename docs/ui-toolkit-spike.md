# UI toolkit spike: egui vs Slint (Windows & Linux Rust shells)

**Date:** 2026-12-29
**Status:** decision draft (confirm visually during native Windows and Linux verification)
**Scope:** Onboarding, Manage Languages, Calibration sheet, and Hotkey/Settings window for `apps/windows` and `apps/linux`. (macOS remains native Swift/AppKit.)

## Criteria

1. Time to ship a searchable list, progress bars, expanders, and dialogs.
2. Native-language rendering: **CJK** (`中文`, `日本語`, `한국어`), **RTL / complex shaping** (`العربية`, `فارسی`, `עברית`, `हिन्दी`, `አማርኛ`).
3. HiDPI scaling on Windows (125%–200% per-monitor) and Linux (X11/Wayland).
4. Binary size / idle RSS (keep TinyTiro low-footprint).
5. Accessibility (screen readers, keyboard navigation).
6. Licensing compatibility with **Apache-2.0**.
7. Shared logic reuse across Windows and Linux.

## Comparison

| Criterion | **egui** (`eframe` + `epaint`) | **Slint** (`i-slint-renderer-skia` / `femtovg`) |
|---|---|---|
| Time to ship list/progress/dialogs | Fast — pure Rust immediate-mode widgets (`ScrollArea`, `ProgressBar`, `CollapsingHeader`, `ComboBox`) with zero separate DSL/build script. | Moderate — clean `.slint` declarative UI with native-looking widgets, extra `build.rs` compile step. |
| CJK glyphs | Requires loading system CJK fallback fonts manually (or bundling a large font, inflating binary size). | Uses system font discovery (DirectWrite on Windows, fontconfig on Linux). |
| **RTL & Arabic/Indic shaping** | **Weak / gap.** Stock `epaint` does not run BiDi reordering or HarfBuzz shaping — Arabic renders disconnected and left-to-right unless you integrate a separate shaper (`rustybuzz` + `unicode-bidi`) and custom layout. | **Strong.** Skia/text-shaping backend handles HarfBuzz/DirectWrite shaping, ligatures, and RTL text much better out of the box. |
| HiDPI | Good on Windows/X11; Wayland fractional scaling depends on winit version. | Good on Windows/X11/Wayland. |
| Binary size / idle RSS | Small (~4–8 MB added, low idle RSS); GPU backend optional (wgpu or glow). | Moderate (~10–20 MB with Skia backend; smaller with FemtoVG, check shaping backend). |
| Accessibility | Optional `accesskit` integration (needs explicit widget wiring). | Built-in `accesskit` support for standard widgets. |
| License | MIT / Apache-2.0 (compatible with TinyTiro's Apache-2.0). | GPLv3 / Royalty-free / Commercial (GPLv3 dependencies require GPLv3 compliance for combined binaries unless a royalty-free or commercial Slint license is used). |

## Recommendation

**Prefer Slint (Skia/text-shaping backend) for the shared Windows/Linux settings & onboarding window**, because TinyTiro displays 94 language codes in their native scripts (`العربية`, `فارسی`, `עברית`, `हिन्दी`, `አማርኛ`, `日本語`, `中文`, `한국어`). Raw `egui` breaks Arabic/RTL shaping without substantial extra plumbing.

All UI state, search filtering, sibling hints, pack-freeing checks, byte formatting, calibration state machine, hotkey parsing, audio resampling, and IPC live in **`apps/desktop` (`tinytiro-desktop`)** with **zero UI-toolkit coupling**, so swapping between Slint and egui later does not touch core or shell logic.

## Open check before committing binary deps

1. On `windows-latest` and `ubuntu-24.04` CI runners, verify Slint Skia build time, binary size, license/distribution approach, and Arabic/CJK glyph rendering against `catalog/languages.json`.
2. Confirm keyboard navigation (Tab/Enter/Esc) and screen-reader labels on onboarding and calibration dialogs.
