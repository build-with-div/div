# Real-font subscripts paint on their nearest row (2026-12-26)

Lane: Chromium fidelity. Owning subsystem: div-paint, text glyph origin
(`snap_aliased_ahem_keyword_baseline` in `crates/div-paint/src/painter.rs`).

## Problem

`wpt/css_flexbox/flexbox-align-self-baseline-horiz-001a` and `-001b` were
exact at 1x and lost it (244 px each) when merge 9b5d2b81
(samples/motion-interactions) reached `next`. Only the 12px
`vertical-align: sub` text differed: Div painted it one device row lower
than Chrome. Layout matched: the subscript's baseline is 66.797 px in Div,
and the pinned Chrome reports the same span box (top 55.797, 12px font with
an ascent of 11).

Merge 9b5d2b81 stopped flooring real-font baselines in flex items and other
boxes; they now go to the nearest device row, as in Chrome. A separate rule
still added one device row to every 12px real-font subscript. That row was
tuned for the floored baseline (floor 66.797 = 66, plus 1 = 67). With the
nearest-row baseline it gave 68.

## Black-box measurement

`exp_sub_baseline.py` (pinned Chrome 147.0.7727.50, offline namespace)
paints `x<span style="vertical-align:…;font-size:12px">x</span>` at box tops
10, 10.3 and 10.7 in block and flex containers, at 1x and 1.25, with shifts
`sub`, `super`, ±3.3 to ±3.8px and 0. Block and flex containers give the
same rows, so the flex item is not special. The row does depend on the
container's own fraction: every case fits the container top rounded to a
device row plus the baseline's distance from that top, rounded (with the
font's unrounded ascent). Div does not model that dependency yet (see
Remaining); for the census pages here it makes no difference, because their
containers sit on whole device rows. Raw output:
`F:\div-out\fidelity\lost-work\exp\exp_sub_baseline.txt`.

Scoring the candidate rules against the census frames of 313 pages at all
four scales (an experiment build with a mode switch, not landed): rounding
the baseline to the nearest row, which is what Div's raster already does,
scores the same as no snapping; flooring loses exact rows at 1.25
(widows-orphans-018 and these two pages). So the +1 row was the only
difference.

## Change

The real-font branch of `snap_aliased_ahem_keyword_baseline` returns the
baseline unchanged. The Ahem branches (quarter-pixel phase rule) are
untouched.

## Verification

- Subset check against `next` e904ae80, 1,603 comparisons (the 313-page
  scoring set plus every css_flexbox page, four scales; report
  `/home/nero/div-out/census/subset/1225-210558-fid-alignbase`): 2 now
  exact (flexbox-align-self-baseline-horiz-001a and -001b at 1, 244 -> 0),
  none worse; both stay exact at 1.25 and 1.5. Subset check, not a census.
- Linux: div-paint lib 309 passed (the subscript unit test now expects a
  real-font subscript to keep its baseline); divui `fractional_baseline` 1
  and `element_pages` 16 passed.

## Remaining

- Chrome rounds a line's baseline relative to its container's rounded top
  (black-box fit above); Div rounds the absolute baseline. They differ only
  when a container sits on a fractional device row. Not modelled yet; no
  census page in the 313-page scoring set depended on it.
- The same two pages still differ at 2 (1328 px): the glyph shapes differ
  (Chrome's subscript ink is one row taller), not their placement. Text
  raster, not this rule.
