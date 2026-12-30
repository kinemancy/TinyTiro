# Templates

## Research note — `design/notes/<id>.md`

```markdown
---
system: <id>
name: <System name>
fetched: YYYY-MM-DD
mode: scoped | full
urls:
  - <url fetched>
---

# <System name> — extraction

**Spacing:** <base unit, scale values, naming>

**Grid:** <columns, gutter, margin, container rules>

**Breakpoints / responsive:** <names, widths, behavior changes>

**Radii & typography:** <radius scale/relations; type sizes, weights, line heights>

**Component & hierarchy rules:** <control heights/density modes, alignment, whitespace and hierarchy points>

**Motion (if published):** <duration scale, easing curves, reduced-motion rules; or "not found in fetched pages">

**Best fit:** <product types/densities>

**Gaps:** <pages not fetched or values not published; or "none">
```

Length: scoped ≤ 250 words (hard cap 300); `--full` ≤ 450 words (hard cap 500). List every URL actually fetched. Only values seen on those pages — never from memory.

## Canonical tokens — `design/tokens.json`

```json
{
  "_meta": {
    "primary_system": "<id>",
    "secondary_system": null,
    "generated": "YYYY-MM-DD",
    "notes": ["design/notes/<id>.md"],
    "borrowed": {}
  },
  "spacing": { "base": 0, "unit": "px", "scale": { "0": 0, "1": 0, "2": 0 } },
  "radius": { "none": 0, "sm": 0, "md": 0, "lg": 0, "full": 0 },
  "typography": {
    "fontFamily": { "sans": "<stack>", "mono": "<stack>" },
    "scale": {
      "body": { "size": 0, "lineHeight": 0, "weight": 400 }
    }
  },
  "breakpoints": { "sm": 0, "md": 0, "lg": 0, "xl": 0 },
  "grid": { "columns": 0, "gutter": 0, "margin": 0, "maxWidth": 0 },
  "components": { "controlHeight": { "sm": 0, "md": 0, "lg": 0 } },
  "motion": {
    "duration": { "unit": "ms", "fast": 0, "normal": 0, "slow": 0 },
    "easing": { "standard": "<cubic-bezier(...)>", "decelerate": "<...>", "accelerate": "<...>" }
  }
}
```

Notes:

- Every numeric value must come from the primary system's note. Omit optional groups (`typography.fontFamily`, `components`, `motion`, etc.) the notes do not support rather than inventing values.
- `motion` is optional and only for values the primary system's note publishes; keep its duration/easing names aligned with that system's naming where it differs.
- If a secondary system supplies a group, record it under `_meta.borrowed`, e.g. `{"breakpoints": "material"}`.
- Values are in px unless the source states another unit; record that unit in the relevant group (`spacing.unit`).
- Project brand colors stay in the app's existing color system unless the project has none.

## Stack adapters

Pick one based on the detected stack. Every adapter is generated from `design/tokens.json`; it is not a second source of truth. When `motion` exists, emit its durations and easings too (CSS: `--motion-<name>` / `--ease-<name>`; Tailwind v4: `--ease-<name>`; Tailwind v3: extend `transitionDuration` / `transitionTimingFunction`).

### Plain CSS / HTML — `design/tokens.css`

```css
/* Generated from design/tokens.json — edit tokens.json and regenerate. */
:root {
  --space-0: <value>px;
  --space-1: <value>px;
  --radius-md: <value>px;
  --text-body-size: <value>px;
  --text-body-line-height: <value>;
  --font-sans: <stack>;
  --control-md: <value>px;
  /* Motion tokens, when present */
  --motion-fast: <value>ms;
  --ease-standard: <cubic-bezier(...)>;
  /* Breakpoints cannot be read from CSS custom properties inside @media:
     sm <value>px · md <value>px · lg <value>px · xl <value>px */
}
```

### Tailwind v4 — `@theme` adapter (for example `design/tokens.css`, imported after `@import "tailwindcss";`)

```css
@theme {
  --spacing-<name>: <value>px;
  --radius-<name>: <value>px;
  --text-<name>: <value>px;
  --text-<name>--line-height: <value>;
  --font-<name>: <stack>;
  --breakpoint-<name>: <value>px;
  --container-<name>: <value>px;
}
```

### Tailwind v3 — fragment for `theme.extend` in `tailwind.config.*`

```js
// Generated from design/tokens.json
spacing: { "<name>": "<value>px" },
borderRadius: { "<name>": "<value>px" },
fontSize: { "<name>": ["<value>px", { lineHeight: "<value>" }] },
screens: { "<name>": "<value>px" },
```

### Existing theme / CSS-in-JS

Extend the project's existing theme file in place (same token names as `design/tokens.json`), or add one generated `design/tokens.ts`/`.js` module imported by it. Do not create a parallel theme system.

## Project guide — `DESIGN.md`

Target 600–900 words; hard cap about 1,200. Every value below must name a token defined in `design/tokens.json`.

```markdown
# DESIGN.md — <Project>

**System:** <Primary name> (`<id>`)<optional: + <Secondary name> for <named gap>> · **Generated:** YYYY-MM-DD
**Tokens:** `design/tokens.json` → `<adapter path>` · **Research:** `design/notes/`

## Project context
- Positioning: ...
- Target users: ...
- Stack / platforms: ...
- Density: ...

## Design system decision
- **Primary:** <name> — <2–3 sentence rationale tied to the context above>
- **Secondary (optional):** <name> — only for <named gap>; borrowed: <groups>
- **Rejected:** `<id>` — <one-line reason>; `<id>` — <one-line reason>; ...
- **Evidence:** `design/notes/<id>.md`

## Tokens
Authoritative values live in `design/tokens.json` and `<adapter path>`. Use only these token names; never inline raw spacing, radius, font-size, breakpoint, grid, or control-size values.

### Spacing
| Token | Value | Use |
| --- | --- | --- |
| `<name>` | ... | <e.g. within-component gap / section gap> |

### Radius
| Token | Value | Use |
| --- | --- | --- |

### Typography
| Token | Size / line height / weight | Use |
| --- | --- | --- |

### Breakpoints & grid
| Breakpoint | Min width | Columns / gutter / margin |
| --- | --- | --- |

Container/max width: ...

### Component sizes
| Token | Value | Use |
| --- | --- | --- |

### Motion (if the system publishes it)
| Token | Value | Use |
| --- | --- | --- |
| `motion.duration.<name>` | ... | ... |
| `motion.easing.<name>` | ... | ... |

## Layout rules
- <container, grid, responsive behavior, stacking rules>

## Whitespace & hierarchy
- <how spacing scale expresses grouping/proximity; 3–5 concrete hierarchy rules>

## Component rules
- <alignment, concentric corners (outer radius = inner radius + padding), control heights, density modes>
- Motion: transitions and interactions use `motion.*` tokens; the optional primitives in the skill's `references/motion.md` follow the same rule, and `prefers-reduced-motion` is honored.

## Do / Don't
| Do | Don't |
| --- | --- |
| ... | ... |

## Visual QA checklist
- [ ] Only tokens used for spacing, radius, typography, breakpoints, control sizes
- [ ] Checked at 375 / 768 / 1280 px (or the project breakpoints above)
- [ ] No horizontal overflow; content wraps and stacks correctly on mobile
- [ ] Alignment: grid edges, baselines, and controls line up
- [ ] Whitespace: grouping is clear, no cramped or floating sections
- [ ] Hierarchy: primary action and headings are obvious at a glance
- [ ] Tap targets and text contrast are adequate
- [ ] Motion (when present) uses `motion.*` tokens and honors `prefers-reduced-motion`

## For agents
- Read this file and the tokens before any frontend change; do not read `design/notes/` unless revising the design system.
- Use tokens only; no arbitrary values, no second design system.
- For motion, prefer the `motion.*` tokens and the skill's `references/motion.md` primitives; do not add animated component collections without asking.
- New reusable value → add a token to `design/tokens.json`, the adapter, and this file first.
- Changing the system or a scale → propose `/design-init --refresh`.
- After frontend changes, run the `design-guidelines` apply/check flow and fix what it finds.
- While implementing a visual component, keep a running list of the taste and design decisions you run into that weren't in the user's prompt. Output them to the user at the end, along with the other options you considered for each one.
```
