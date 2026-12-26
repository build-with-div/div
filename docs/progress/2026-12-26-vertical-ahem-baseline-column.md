# Sideways Ahem baselines go to the nearest device column (2026-12-26)

Lane: Chromium fidelity. Owning subsystem: div-paint, glyph origin of a
clockwise (sideways) text run (`paint_text_glyphs` in
`crates/div-paint/src/painter.rs`).

## Problem

33 css_grid coverage rows, all `alignment_self-baseline_grid-self-baseline-*`
pages, were exact at 1, 1.25 and 2 but differed at 1.5. Every difference was
a 1-device-px-wide vertical line at the edges of Ahem glyph boxes: Div
painted each sideways Ahem run one device column left of Chrome.

Their baselines sit on half device columns at 1.5 (for example, a 24px Ahem
run at 1.5 has its translation at 112.3125 and its baseline offset 28.8125,
so its baseline column is 83.5). Chrome puts that baseline on column 84;
Div's raster put it on 83. The old rule only snapped the rotation anchor of
vertical-lr runs with aliased edging, which does not move a half-column
baseline to the next column.

## Change

For a sideways run of Ahem glyphs, in either vertical writing mode and with
any edging, the translation is chosen so the baseline column is rounded half
up: `floor(column + 0.5)`. It replaces the vertical-lr-only anchor snap.

## Verification

- Experiment build with the rule behind a switch, scored against the
  census frames of 222 pages (all writing-modes, vertical and self-baseline
  ids plus the 33 rows) at all four scales: 795 exact without the rule, 828
  with it, none worse. Rounding the anchor instead of the baseline column
  scored 787 (worse).
- Subset check of d73a5d8b against `next` e904ae80, 4,540 comparisons
  (those 222 ids plus every css_grid page, four scales; report
  `/home/nero/div-out/census/subset/1225-211629-fid-vahem`): 33 now exact
  (all at 1.5), 4 better (the three -007-ref pages at 1.5 and
  scroll-markers_scroll-buttons-enabled-vertical-ltr at 1.25, 64 -> 38),
  none worse. Subset check, not a census.
- Linux: div-paint lib 309 passed; divui `element_pages` 16 and
  `fractional_baseline` 1 passed.

## Remaining

- Real-font sideways runs are unchanged; no measured page needed them.
- grid-self-baseline-horiz-007-ref, vertical-lr-007-ref and
  vertical-rl-007-ref still differ at 1.5 by about 63,000 px for another
  reason (not investigated).
