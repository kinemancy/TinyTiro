---
system: ant
name: Ant Design
fetched: 2026-12-29
mode: scoped
urls:
  - https://ant.design/docs/spec/layout/
  - https://ant.design/docs/spec/font
  - https://ant.design/docs/spec/motion
  - https://ant.design/docs/spec/alignment
  - https://ant.design/docs/spec/proximity
---

# Ant Design — extraction

**Spacing:** Base unit 8 px; all values multiples of 8. Vertical spacing y = 8 + 8·n (n ≥ 0); three formats — 8 px small, 16 px middle, 24 px large.

**Grid:** 24-column raster on a 1440 design board (example content area 1168 wide). Gutter fixed, columns flex; blocks defined by start/end column.

**Breakpoints / responsive:** no named breakpoints published. Left-right layout fixes nav, scales work area; top-bottom scales content once side margins reach minimum. Target resolutions: 1920, 1440, 1366, 1280.

**Radii & typography:** radius not published. Base size 14, line height 22; 10-size scale (image-only table), keep 3–5 sizes per system. Weights 400/500/600. System font stack; tabular-nums for numbers; WCAG AAA 7:1 contrast.

**Component & hierarchy rules:** (1) Proximity — close items form one unit; groups separated by larger spacing. (2) Three spacing formats plus "guides" express hierarchy. (3) Left-align titles and text to one starting point. (4) Right-align form-label colons. (5) Right-align numbers, equal decimal places. (6) Control heights/density not published.

**Motion:** principles only (natural, performant, concise); disappearances faster, no per-item delay. Durations, easings, reduced-motion not published.

**Best fit:** enterprise back-office, data-heavy admin UIs; desktop-first (1440 board), medium density.

**Gaps:** Grid component page not fetched: gutter values, outer margins, max-width/container, breakpoint widths not found in fetched pages. Radii, control heights/density, full type scale, motion durations/easings/reduced-motion not found in fetched pages.
