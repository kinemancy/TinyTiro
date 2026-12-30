---
system: atlassian
name: Atlassian Design System
fetched: 2026-12-29
mode: scoped
urls:
  - https://atlassian.design/foundations/spacing/
  - https://atlassian.design/foundations/grid/
  - https://atlassian.design/foundations/typography/
  - https://atlassian.design/foundations/radius/
  - https://atlassian.design/foundations/motion/
---

# Atlassian Design System — extraction

**Spacing:** 8px base = `space.100`; suffix = % of base. Scale px: 0, 2, 4, 6, 8, 12, 16, 20, 24, 32, 40, 48, 64, 80 (small/medium/large 0–8/12–24/32–80px); negatives −2 to −32px.

**Grid:** 12 main-content columns. Fixed-wide 1296px (default), narrow 864px (long-form), fluid unlimited. Top-level containers align to columns; inner items and overlays use space tokens.

**Breakpoints / responsive:** Viewport-based; cols/gutter/margin: `xxs` 320–479 = 2/12/16px; `xs` 480–767 and `s` 768–1023 = 6/12/16; `m` 1024–1439, `l` 1440–1767, `xl` 1768+ = 12/16/32. Always include mobile.

**Radii & typography:** Radius px (xsmall/small/medium/large/xlarge/xxlarge/full): 2/4/6/8/12/16/999; focus ring radius +2px, offset 2px. Fonts: Atlassian Sans/Mono. Headings Bold size/line: XXS 12/16, XS 14/20, S 16/20, M 20/24, L 24/28, XL 28/32, XXL 32/36. Body Regular: 12/16, 14/20, 16/24 (plus Medium, Bold). Metric Bold 16/20–28/32; code 12/20; tokens in rem.

**Component & hierarchy rules:** Group similar items consistently; related closer, unrelated farther; rank via size and whitespace; vary rhythm, optically adjust; headings h1–h6 descend, one h1, no skips; small controls use space tokens.

**Motion:** Early access. Interactions 50–150ms; transitions 150–400ms (dropdown 150, modal 250). Easings: `cubic-bezier(0, 0.4, 0, 1)`, `(0.4, 0, 0, 1)`, `(0.6, 0, 0.8, 0.6)`, `(0.4, 1, 0.6, 1)`. Reduced motion: off/instant.

**Best fit:** Dense, data-heavy SaaS apps (dashboards, tables, forms).

**Gaps:** Control heights, density modes, motion token names not found; layout, border, elevation not fetched.
