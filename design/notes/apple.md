---
system: apple
name: Apple Human Interface Guidelines
fetched: 2026-12-29
mode: scoped
urls:
  - https://developer.apple.com/design/human-interface-guidelines/layout
  - https://developer.apple.com/design/human-interface-guidelines/layout.md
  - https://developer.apple.com/design/human-interface-guidelines/typography.md
  - https://developer.apple.com/design/human-interface-guidelines/spatial-layout.md
  - https://developer.apple.com/design/human-interface-guidelines/layout-and-organization.md
  - https://developer.apple.com/design/human-interface-guidelines/accessibility.md
---

# Apple — extraction

**Spacing:** No base unit/scale/naming published. Padding only: ~12 pt around bezeled controls, ~24 pt bezel-less; visionOS centers ≥60 pt apart (≥16 pt gap).

**Grid:** No column/gutter/margin system. tvOS: 2–9 columns, width 860 pt (2-col) to 160 pt (9-col); horizontal spacing 40 pt, min vertical 100 pt; safe area 60 pt top/bottom, 80 pt sides.

**Breakpoints / responsive:** Compact/regular size classes per dimension; no pixel widths. Lay out by size class, not device/orientation. Functionality constant; density changes. Larger text stacks, drops columns.

**Radii & typography:** No radius scale; fonts SF, NY. Default/min text (pt): iOS 17/11, macOS 13/10, tvOS 29/23, visionOS 17/12, watchOS 16/12. Weights Regular–Bold. iOS Large (size/leading): Large Title 34/41, Title1 28/34, Title2 22/28, Title3 20/25, Headline 17/22 Semibold, Body 17/22, Callout 16/21, Subhead 15/20, Footnote 13/18, Caption1 12/16, Caption2 11/13.

**Component & hierarchy rules:** Default/min control size (pt): iOS 44/28, macOS 28/20, tvOS 66/56, visionOS 60/28, watchOS 44/28. Order content top-to-bottom, leading-to-trailing. Align elements; indent for hierarchy. Group related items via negative space, containers, separators. Use progressive disclosure. Elevate controls via Liquid Glass/scroll-edge effect.

**Motion (if published):** No durations/easings published. Reduce Motion: fewer automatic/repetitive animations, fades over axis moves, tighter springs.

**Best fit:** Touch-first Apple-platform apps; moderate density, generous targets.

**Gaps:** Spacing scale, radii, breakpoint widths, max-width, motion durations/easings not found in fetched pages; Motion page unfetched.
