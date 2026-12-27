# Area paint: review findings settled (25 December 2026)

What changed, each with a test that failed before:

- Inline SVG: a group opacity folded into its one draw no longer goes to a shape that draws nothing; `requiredExtensions`, `systemLanguage` and
  `switch` work; `transform` is a presentation attribute, so `transform: none` wins over it, also on an outer `svg`; `filter` applies inside an `svg`.
- `::backdrop` lengths under a display scale were fixed in `2026-12-25-dom-review.md`; six backdrops at scales 1, 1.5 and 2 now match Chromium's frames.
- Damage: inline SVG, themed control parts (`textarea`, date inputs) and the top layer are recorded through the tracked canvas. Before, one of them on
  the page made every change damage the whole window. A frame with a top layer counts as one paint for the image caches.
- Recording reuse (off by default): a replayed opacity group keeps its LCD text.

Evidence: `tests/fidelity/fixtures/area-paint-v1`, frames of Chromium 147.0.7727.50 by `tools/qualification/capture_area_paint_oracle.py`, two identical runs.
Verify: `cargo test -p divui --features testing --test area_paint_oracle --test inline_svg --test inline_svg_corpus`,
`cargo test -p div-engine --test paint_damage`, `cargo test -p div-paint`.

Named gaps: the user's language is always `en-US`, not the system's; an outer `svg` whose conditions fail paints nothing but keeps its box; gradients and
patterns in an `svg` still damage their own shapes in every frame; `mix-blend-mode`, `isolation` and `clip-path` shapes do nothing inside an `svg`; a
filter or mask inside an `svg` does not turn LCD text off in the page's opacity groups.
