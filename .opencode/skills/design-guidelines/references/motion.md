# Motion layer (optional)

Use when a page needs interaction polish — transitions, layout shifts, animated numbers, drag-and-drop — beyond what `DESIGN.md` fixes. Load it only in apply mode, and only when motion is actually in scope.

Motion stays token-driven and follows the same rules as the rest of the skill:

- Durations and easings live in `design/tokens.json` under `motion` (schema in `references/templates.md`), copied only from the primary system's note. If a reusable value has no token, add it to `tokens.json`, every adapter, and `DESIGN.md` first — never hard-code a duration or curve in a component.
- These libraries are implementation primitives, not design systems. Use them with the primary system's tokens; their defaults never override spacing, radius, typography, or color tokens.
- Honor `prefers-reduced-motion`: state the fallback in `DESIGN.md` and confirm it in the rendered check.

## Primitives (checked 2026-12-29, all MIT)

| Library | Repo | Use for |
| --- | --- | --- |
| Motion | https://github.com/motiondivision/motion | Springs, layout shifts, enter/exit transitions (React and JS) |
| Bézier Easing | https://github.com/gre/bezier-easing | Cubic-bezier evaluation for JS-driven motion when CSS easing is not enough; backs custom easing tokens |
| NumberFlow | https://github.com/barvian/number-flow | Rolling digits with aligned symbols for counters, prices, stats (React, Vue, Svelte, TS/JS) |
| dnd-kit | https://github.com/clauderic/dnd-kit | Drag-and-drop for reorderable lists and boards; settle animations use motion tokens |

## Not included on purpose

- Animated component collections (Magic UI, React Bits, Animate UI, affectUI) — they carry their own visual taste and compete with the primary system's component rules; adopt one only when the user explicitly asks.
- Effect replicas such as Liquid Glass React — decorative, not a token source.

## Verification

Static screenshots catch rest states, not timing. In the rendered check, confirm start/end states and that only `motion.*` tokens are used; flag timing/easing review as a human or vision check when the model cannot observe animation.
