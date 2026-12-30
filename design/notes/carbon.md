---
system: carbon
name: IBM Carbon Design System
fetched: 2026-12-29
mode: scoped
urls:
  - https://carbondesignsystem.com/building-blocks/foundations/spacing/overview
  - https://carbondesignsystem.com/building-blocks/foundations/2x-grid
  - https://carbondesignsystem.com/building-blocks/foundations/typography
  - https://carbondesignsystem.com/building-blocks/foundations/motion
  - https://carbondesignsystem.com/building-blocks/foundations/spacing/code
---

# IBM Carbon Design System — extraction

**Spacing:** Tokens `$spacing-01`–`$spacing-13`: 2, 4, 8, 12, 16, 24, 32, 40, 48, 64, 80, 96, 160 px (rem 0.125–10). Multiples of 2, 4, 8; numeric naming; also `center`, `auto`, `gutter`. Not responsive; may step at breakpoints.

**Grid:** 8 px mini unit. Breakpoints: Small 320 px (4 cols), Medium 672 (8), Large 1056 (16), X-Large 1312 (16), Max 1584 (16). Padding 16 px; margins 0/16/16/16/24 px; optional gutters total 32 px. Fixed sizing scale 8–80 px; aspect ratios 1:1, 2:1, 2:3, 3:2, 4:3, 16:9.

**Breakpoints / responsive:** Column count fixed per breakpoint; expressive headings and spacing may change size.

**Radii & typography:** IBM Plex; scale 12–92 px (rem 0.75–5.75); weights 300/400/600; productive (`-01`) and expressive (`-02`) sets. Radii: gap.

**Component & hierarchy rules:** (1) Closer elements read as related; distance weakens that. (2) More surrounding space signals higher importance. (3) Whitespace lets the eye rest; avoid crowding whole pages. (4) Align type to the padding edge, never on padding. (5) Maintain visible key lines. (6) SemiBold for section headers, not long text.

**Motion:** Durations: fast-01 70ms, fast-02 110ms, moderate-01 150ms, moderate-02 240ms, slow-01 400ms, slow-02 700ms. Easing (productive/expressive): standard `cubic-bezier(0.2,0,0.38,0.9)` / `cubic-bezier(0.4,0.14,0.3,1)`; entrance `(0,0,0.38,0.9)` / `(0,0,0.3,1)`; exit `(0.2,0,1,0.9)` / `(0.4,0.14,1,1)`. Always provide static alternatives and reduced-motion designs.

**Best fit:** Enterprise product UI and data-dense dashboards; productive motion/type for task focus, expressive for editorial/marketing moments.

**Gaps:** Radii, line heights, container max-width, control heights/density modes, explicit `prefers-reduced-motion` rule: not found in fetched pages.
