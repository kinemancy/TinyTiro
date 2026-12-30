# AGENTS.md — TinyTiro

## Design flow
This project uses the `design-guidelines` skill at `.opencode/skills/design-guidelines/SKILL.md`.

- Read `DESIGN.md` and `design/tokens.json` (plus the Swift/AppKit adapter `design/TinyTiroTokens.swift`) before any UI change. Do not read `design/notes/` unless revising the design system.
- Use tokens only: all spacing, radius, typography, breakpoints, grid, and control dimensions come from `design/TinyTiroTokens.swift` / `design/tokens.json`. No arbitrary values and no second design system.
- A new reusable value → add it to `design/tokens.json`, `design/TinyTiroTokens.swift`, and the `DESIGN.md` table first (labelled with its source).
- Changing the selected system or scale → propose `/design-init --refresh`; never edit it silently.
- After UI changes, run the apply/check flow: render and inspect at the project widths (`grid.narrowWidth` 864 px and `breakpoints.s` 768 px), check against the Visual QA checklist in `DESIGN.md`, fix violations, and report anything remaining.
- Respect `motion.*` tokens and Reduce Motion (`motion.reducedMotion`).
- While implementing a visual component, log taste/design decisions not fixed by `DESIGN.md` or tokens and report the alternatives considered.
