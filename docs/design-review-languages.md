# Design review — TinyTiro Languages window & flow

**Date:** 2026-12-29
**Basis:** `DESIGN.md` (Apple HIG primary + Atlassian secondary for borrowed numeric scales), `design/tokens.json`, `design/TinyTiroTokens.swift`
**Evidence reviewed:** offscreen captures `docs/screenshots/languages-onboarding.png` / `languages-installed.png` / `languages-dark.png` (864×720) and `calibration.png` (560×287), plus narrow-width 768×720 captures, and `apps/macos/Sources/TinyTiro/LanguageManager.swift` and `CalibrationSheet.swift`.
**Not covered here:** live keyboard/voice interaction, VoiceOver, Dark Mode / Increased Contrast, full-screen and reduced-motion behavior (needs a live GUI pass).

## Verdict

The window is clean, native, and feature-complete: onboarding communicates "nothing downloads without confirmation", search is full-width, list rows group by pack with a working variants expander and tooltip, and calibration is confirm-only. The main design gaps are **visual hierarchy** (the primary action and row actions all look secondary; rows are crowded), **token drift** (11/12 pt text, radius 10, spacing 18/10/1, width 860), **duplicated/jargon metadata** ("Primary", repeated pack size), and the **calibration sheet's empty bottom half**.

## Findings (prioritized)

### P1 — Primary actions do not read as primary
- `Done`/`Start Dictating` is configured with `keyEquivalent = "\r"` at regular size (`LanguageManager.swift:219-222`) but renders as a plain gray rounded button in the enabled `02-installed.png` snapshot. `Detect from Voice…` has identical weight next to it.
- `Add Selected Language` in calibration likewise has no accent/default-button styling until enabled (`CalibrationSheet.swift:106-110`).
- **Recommendation:** give each window exactly one default/primary button with accent styling (`.bezelColor = .controlAccentColor` or window default button cell) at `components.controlHeight.default` (28 pt). Keep `Detect from Voice…` clearly secondary.

### P1 — Token drift in type, radius, spacing, and width
Source audit (literals in the two view files) vs `DESIGN.md` tokens:

| Area | Current literals | Token target |
| --- | --- | --- |
| Typography | 13, 12, 11 pt (plus monospaced digits 13) | `typography.scale.body.size` 13 pt, `typography.scale.caption.size` 10 pt only |
| Banner radius | `cornerRadius = 10` | `radius.xlarge` 12 pt or `radius.large` 8 pt |
| Window width / height | `860×720` fixed min size | `grid.narrowWidth` 864 pt, min width `breakpoints.s` 768 pt |
| Outer inset | 20 horizontal, **18** vertical | `spacing.scale.250` 20 pt |
| Banner insets / footer spacing | 12×**10**, **10** | `spacing.scale.150` 12 pt / `spacing.scale.200` 16 pt |
| Group gaps | 1, 4, 6, 8, 10, 12 | `spacing.scale.075` 6, `.100` 8, `.150` 12 (use 0 or 2 for 1) |
| Control sizes | 13 `.small` controls vs 2 `.regular` | `components.controlHeight.default` 28 pt; reserve compact controls for ≥ `components.controlHeight.min` 20 pt |

- **Recommendation:** replace raw literals with `TinyTiroDesign` constants (add the file to the app target), set the window to 864×720 (min 768×600), and change banner radius to `radius.xlarge` (12) and vertical inset to `spacing.scale.250` (20). Decide the type-scale question explicitly: either collapse 11/12 pt metadata to 10 pt caption + 13 pt body, or run `/design-init --full --refresh` to fetch Apple's macOS text styles and define those as tokens.

### P1 — Active list is crowded and hides the pack-freeing consequence
- Each active row carries up to 5 bordered `.small` controls (`Use`/`Download`/`↑`/`↓`/`Remove`, `LanguageManager.swift:424-448`). `Remove` looks as prominent as `Use` and `Download`, and the `↑`/`↓` arrow buttons have no tooltip or accessibility label (only the sibling hint sets `.toolTip` at line 596).
- The subtitle is `Pack en-ru-uk installed · Primary` (`:418`): **"Primary"** is a curation concept users do not need, and there is no inline note that removing a language frees its pack only when no sibling is active (only an after-the-fact footer message at `:729-743`).
- **Recommendation:** show a compact per-row note (`Removing frees pack en-ru-uk` vs `Pack shared with another active language`) using the same logic as `removal_frees_pack`; drop "Primary"/"Variant" jargon from rows; make `Remove` destructive-styled and separated from ordering controls; add tooltips + accessibility labels to `↑`/`↓`; consider row-click / radio-style selection instead of a separate `Use` button.

### P1 — Calibration sheet is under-filled and shows empty result chrome
- `CalibrationSheet` is fixed at 560×500 (`CalibrationSheet.swift:36`) while the stack's bottom is `lessThanOrEqualTo` the content bottom (`:130`), leaving ~170 px of blank space in `03-calibration.png`.
- `Detected language (top 3):` and an empty `candidatesStack` are shown before any recording (`:85-91`, `:120`), and the long "Known limits" paragraph (`:60-62`) occupies prime attention.
- **Recommendation:** size the sheet to fit its content initially (or use `bottomAnchor.constraint(equalTo:)` with a height around 360 pt) and grow only when candidates appear; hide the candidates title/stack until results; move "Known limits" behind a disclosure/help affordance or shorten it to one line.

### P2 — Duplicated metadata and section headers
- Pack header shows `Not installed · 41.2 MB` (`:505-512`, `:553-573`) and each missing pack row repeats `41.2 MB` at `:621`. Single-language packs read as `Pack am` followed by `Amharic — አማርኛ [am]` plus a redundant `Primary` tag (`:585`).
- Active rows also show `Current` plus `Active` in the catalog row (`:630-639`).
- **Recommendation:** show the pack header only when a pack has multiple primary groups (or fold `Pack <id>` into row metadata); keep size once (header or row); drop `Primary` and redundant `Active` tags.

### P2 — Download progress has no progress bar
- Installing rows show a text label `Downloading 33%` + `Cancel` (`:608-615`); there is no determinate progress control.
- **Recommendation:** add an `NSProgressIndicator` (bar, min 0 max 1) beside the label, sized to tokens; keep `Cancel` and failure `Retry` states.

### P2 — Onboarding banner density & permission prominence
- Banner packs a 3-line paragraph with `Welcome to TinyTiro` bolded, plus two `.small` permission buttons (`:130-156`, `:331`), with `12×10` margins and radius 10.
- **Recommendation:** separate heading (13 pt semibold) from concise body; use `spacing.scale.150` (12 pt) padding and `radius.xlarge` (12); use regular/28 pt or at least 20 pt minimum buttons; show permission buttons only while a permission is missing and move their result into the footer status.

### P2 — Copy polish
- "Known limits" mixes `Türkçe/Azerbaycan, Русский/Українська, Norsk/Dansk/Svenska` (`CalibrationSheet.swift:60`); check native names against `catalog/languages.json` for consistency.
- Candidate rows expose `pack fr-de` (`:284`), which is internal jargon; show the human-readable pack cost instead (e.g. `downloads 41.2 MB once`).
- Hotkey line says "Change the order above to change cycling" — helpful; consider showing the same chord glyphs in the footer to tie it to `⌥Space`.

## What works well
- Window remains constrained at 860 px; long sibling hints wrap to two lines and have a full tooltip.
- Native SF/system colors and standard controls; skeleton tracks Dark Mode via semantic colors (`.labelColor`, `.secondaryLabelColor`, `.controlAccentColor`, `.systemOrange/Green`).
- Onboarding explicitly states that packs download only on confirmation; calibration audio is in-memory, confirm-only, and has a manual fallback.
- Disabled states are used correctly (`Start Dictating` disabled until shared models + current pack are ready; `Detect from Voice…` disabled during installs; `Remove` disabled at one active language).

## Visual QA checklist (against DESIGN.md)

| Check | Result | Evidence |
| --- | --- | --- |
| Only tokens used for spacing/radius/type/breakpoints/controls | **FAIL** | 11/12 pt text, radius 10, spacing 18/10/1, width 860, `.small` controls (audit table above) |
| Checked at narrow width / breakpoint | **PARTIAL** | 860×720 captured; min width 720 height fixed, not checked at 768×600 |
| No horizontal overflow; labels wrap/truncate | **PASS** (capture) | sibling hints wrap, footer truncates; long pack ids truncate |
| Header, rows, actions, footer share 20 pt inset | **PARTIAL** | horizontal 20 pt; vertical 18 pt; document edge 10/12 pt |
| Grouping clear | **PARTIAL** | active list / divider / catalog hierarchy clear; pack header duplicates row size |
| Primary action obvious | **FAIL** | `Start Dictating` and `Detect from Voice…` same gray weight |
| Contrast & control height | **PARTIAL** | semantic colors adapt; `.small` controls used for 13 of 15 buttons |
| Motion uses `motion.*` and honors Reduce Motion | **N/A in capture** | UI is mostly static/rebuild; verify live Reduce Motion |

## Taste / design decisions surfaced (not fixed by the prompt or tokens)
1. **Type scale:** strict 13/10 pt vs adding 11/12 pt "subhead/caption" tokens from a fuller Apple HIG extraction. Current UI needs an intermediate size for metadata; options: collapse metadata to 10 pt, or refresh tokens with evidence.
2. **Banner corner radius:** `radius.xlarge` 12 pt (softer, matches current feel) vs `radius.large` 8 pt (more compact).
3. **Row actions:** compact icon buttons with tooltips vs text buttons; `Use` as row selection vs separate button. Options trade discoverability against clutter.
4. **Calibration window height:** fit content (~360 pt, grows after results) vs fixed 500 pt with an intentional hint/illustration.
5. **Single-language pack headers:** keep pack header for consistent scanning vs hide when pack id adds no information.
6. **Progress presentation:** inline `NSProgressIndicator` + percent vs percent text only.

## Resolution (implemented 2026-12-29; re-verified 2026-12-30)

The P1/P2 findings above were fixed in `LanguageManager.swift` and `CalibrationSheet.swift` using `TinyTiroDesign` tokens (`design/TinyTiroTokens.swift`, now compiled into the app via `scripts/build-app.sh`):

- **Tokens only:** both view files have zero raw `systemFont(ofSize:)` literals, spacing constants, corner radii, or `.small` control sizes; text uses `typography.scale.body.size` (13 pt) and `typography.scale.caption.size` (10 pt) with `TinyTiroDesign.Typography.Weight` values only.
- **Window & layout:** default 864×720 (`grid.narrowWidth`), resizable with min 768×600 (`breakpoints.s`); outer inset 20 (`spacing.scale.250`); banner radius 12 (`radius.xlarge`) and 12 pt padding (`spacing.scale.150`).
- **Hierarchy:** `doneButton` and `confirmButton` use accent styling (`bezelColor = .controlAccentColor`, default `keyEquivalent`); calibration switches the accent between `Start Recording` and `Add Selected Language` so there is one primary action at a time.
- **Active list:** "Primary/Variant" jargon removed; subtitles show pack state plus `Removing frees pack <id>` or `Shared with <languages>`; `Remove` marked `hasDestructiveAction` and separated by `spacing.scale.150`; `↑`/`↓` and `Remove` have tooltips and accessibility labels; all buttons regular size (28 pt).
- **Catalog:** duplicated size removed from rows (size stays in the pack header); pack header uses caption size; installing rows show a determinate `NSProgressIndicator` bar + percent + `Cancel`; `Installed` label shown only on non-active installed rows.
- **Onboarding banner:** title (13 pt semibold) separated from concise body; permission buttons are regular size and hidden once Microphone/Accessibility are granted; copy keeps the "nothing downloads until you confirm" promise.
- **Calibration sheet:** sheet now fits content (`560×287` initial vs 500 fixed before), candidates title/stack hidden until results exist, "Known limits" shortened with `Azərbaycanca`, candidate rows show human-readable download cost instead of internal `pack <id>`, stale selection cleared when a new recording starts.

**Re-verified:** fresh offscreen captures at 864×720 and 768×720 (onboarding/installed), pack-sharing active state (`en`, `fr`, `de` with `fr-de` shared), Dark Mode for manager and calibration sheet (`560×287`), and calibration initial state. `./tests/run-all.sh`: 19 + 66 + 29 = 114 checks passed; `cargo test --workspace`: 9 + 14 = 23 passed.

**Still unverified (needs a live GUI pass):** accent rendering when the window is key (offscreen captures render inactive windows gray), candidate-results layout after a real recording, VoiceOver reading order, Increased Contrast, and Reduce Motion behavior.
