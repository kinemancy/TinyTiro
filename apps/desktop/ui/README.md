# Shared Slint UI (Windows & Linux)

These `.slint` files define the cross-platform onboarding, Manage Languages,
and calibration views matching the macOS app (`apps/macos/Sources/TinyTiro/`).

- `app.slint`: single root entry re-exporting both windows/sheets for
  `slint_build::compile(...)` + `slint::include_modules!()`.
- `tinytiro.slint`: `LanguageManagerWindow` (onboarding banner, hotkey/Wayland
  guidance, searchable pack-grouped list, variants expander, sibling hints,
  download progress/cancel/retry, active reorder/remove with pack-freeing note,
  disk usage, **Detect from Voice…**).
- `calibration.slint`: `CalibrationSheet` (on-demand `tinylid.bin` download,
  in-memory recording, top-3 candidates + confidence, manual fallback,
  confirm-only add/download).

Both `apps/windows` and `apps/linux` reference this directory directly when
built with Slint (`slint-build` in `build.rs` with the Skia backend for
CJK/RTL text shaping; note Slint's GPLv3/royalty-free licensing for distributed
binaries). Keeping them here avoids coupling `tinytiro-desktop`'s
core logic crate to any UI renderer so `cargo test --workspace` stays fast and
offline on macOS.
