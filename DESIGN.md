# DESIGN.md — TinyTiro

**System:** Apple Human Interface Guidelines (`apple`) + Atlassian Design System (`atlassian`) for named gaps · **Generated:** 2026-12-29
**Tokens:** `design/tokens.json` → `design/TinyTiroTokens.swift` · **Research:** `design/notes/`

## Project context
- **Positioning:** Apache-2.0 local, exact, low-footprint hotkey dictation over tinyasr; no LLM cleanup, history, or web UI.
- **Target users:** macOS 14+ users who dictate by shortcut with a small language set.
- **Stack / platforms:** native Swift/AppKit shell over Rust core `tinytiro-core`; Windows/Linux Slint shells reuse the same flow.
- **Density:** spacious menu-bar utility. Primary surfaces: **TinyTiro Languages** (onboarding + Manage Languages) and **Detect Language from Voice**.

## Design system decision
- **Primary:** **Apple Human Interface Guidelines** (`apple`) — Apple-native; HIG supplies SF typography (macOS default 13 pt / minimum 10 pt), control heights (default 28 pt / minimum 20 pt), compact/regular size classes, grouping via negative space/containers/separators, progressive disclosure, and Reduce Motion.
- **Secondary:** **Atlassian Design System** (`atlassian`) — only for scoped Apple HIG gaps: spacing, radius, breakpoints, grid, motion (labelled `[from atlassian]`).
- **Rejected:** `material` (missing scales); `fluent` (missing radius/motion/control heights); `carbon` (no radius); `ant` (no radii/breakpoints/motion); `atlassian` (dense SaaS; secondary only).
- **Evidence:** `design/notes/apple.md`, `design/notes/atlassian.md`

## Tokens
Values live in `design/tokens.json` and `design/TinyTiroTokens.swift`; use token names only.

### Spacing [from atlassian]
| Token | Value |
| --- | --- |
| `spacing.base` | 8 px (suffix = % of base) |
| `spacing.scale.*` | 0, 2, 4, 6, 8, 12, 16, 20, 24, 32, 40, 48, 64, 80 px (keys `0`…`1000`) |

### Radius [from atlassian]
| Token | Value |
| --- | --- |
| `radius.xsmall` / `small` / `medium` / `large` / `xlarge` / `xxlarge` / `full` | 2 / 4 / 6 / 8 / 12 / 16 / 999 px |

### Typography [from apple]
| Token | Value |
| --- | --- |
| `typography.scale.body.size` | 13 pt, `typography.weights.regular` (macOS default) |
| `typography.scale.caption.size` | 10 pt, `typography.weights.regular` (macOS minimum) |
| `typography.weights.semibold` / `bold` | semibold / bold for headers, emphasis |

Font: `typography.fontFamily.sans` = SF (`NSFont.systemFont`).

### Breakpoints & grid [from atlassian]
| Token | Value |
| --- | --- |
| `breakpoints.xxs` / `xs` / `s` / `m` / `l` / `xl` | 320 / 480 / 768 / 1024 / 1440 / 1768 px |
| `grid.byBreakpoint` | `xxs` 2 cols, `xs`/`s` 6 cols (12 gutter, 16 margin); `m`/`l`/`xl` 12 cols (16 gutter, 32 margin) |

Container: `grid.maxWidth` 1296 px, `grid.narrowWidth` 864 px; the Languages window sits at `grid.narrowWidth` (between `breakpoints.s` and `breakpoints.m`).

### Component sizes [from apple]
| Token | Value |
| --- | --- |
| `components.controlHeight.default` / `components.controlHeight.min` · `components.padding.bezeled` / `components.padding.bezelLess` | 28 / 20 pt · 12 / 24 pt |

### Motion [from atlassian]
| Token | Value |
| --- | --- |
| `motion.duration.*` | 50–150 / 150–400 / 150 / 250 ms (interaction / transition / dropdown / modal) |
| `motion.easing.standard` / `decelerate` / `emphasized` / `accelerate` · `motion.reducedMotion` | `cubic-bezier(0, 0.4, 0, 1)` / `(0.4, 0, 0, 1)` / `(0.4, 1, 0.6, 1)` / `(0.6, 0, 0.8, 0.6)` · `off/instant` |

## Layout rules
- Pin the window to `grid.narrowWidth` (864 px); never let long labels widen it.
- Use `spacing.scale.250` (20 px) outer inset, `spacing.scale.300` (24 px) between sections, `spacing.scale.100`–`200` (8–16 px) row gaps.
- Controls use `components.controlHeight.default` (28 pt); compact controls may use `components.controlHeight.min` (20 pt). Single-column stack; progressive disclosure (`Variants (N) ▾`).

## Whitespace & hierarchy
- Tight spacing (`spacing.scale.100`–`150`) for related items; `spacing.scale.250`–`300` or a divider between groups.
- Order: onboarding banner → hotkey guidance → search → active languages → all languages → footer.
- Use two Apple macOS sizes (`typography.scale.body.size` 13 pt, `typography.scale.caption.size` 10 pt) plus weight; never below 10 pt.
- One primary action per surface (`Start Dictating` / `Done`; `Add Selected Language`); respect `motion.reducedMotion`.

## Component rules
- Native SF typography; rounded bordered `NSButton` controls in sentence case at `components.controlHeight.default`.
- Concentric corners; banners/cards use `radius.xlarge` (12 px) or `radius.large` (8 px).
- Rows: progress bar with `Cancel`; failures show `Retry`; installed show `Add` (or `Active`).
- Calibration audio stays in memory; confirm-only add/download. Motion uses `motion.*` tokens (`motion.reducedMotion` = instant).

## Do / Don't
| Do | Don't |
| --- | --- |
| Use `design/TinyTiroTokens.swift` tokens | Inline raw values or arbitrary radii |
| Keep width at `grid.narrowWidth`; wrap/truncate | Let sibling hints widen the window |
| Use `components.controlHeight.default` for buttons | Mix compact and regular heights |
| Confirm onboarding explicitly | Auto-download or auto-add languages |

## Visual QA checklist
- [ ] Only tokens used for spacing, radius, type, breakpoints, controls
- [ ] Checked at `grid.narrowWidth` (864 px) and `breakpoints.s` (768 px); no horizontal overflow
- [ ] Controls at `components.controlHeight.default` (28 pt); text ≥ 10 pt
- [ ] Header, rows, actions, footer share `spacing.scale.250` inset
- [ ] Primary action obvious at a glance
- [ ] Motion uses `motion.*` tokens and honors `motion.reducedMotion`

## For agents
- Read `DESIGN.md` + `design/tokens.json` (+ `design/TinyTiroTokens.swift`) before frontend changes; do not read `design/notes/` unless revising.
- Use tokens only; no arbitrary values, no second system. New value → add to `design/tokens.json`, the Swift adapter, and this file first.
- Changing the system or scale → propose `/design-init --refresh`. After frontend changes, run the apply/check flow, fix violations, and log taste decisions with alternatives.
