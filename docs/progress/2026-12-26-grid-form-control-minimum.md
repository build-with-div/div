# Grid items: form controls keep their content-based minimum (2026-12-26)

Lane: Chromium fidelity. Owning subsystem: div-layout, grid item automatic
minimum size (`crates/div-layout/src/grid/solver.rs`).

## Problem

`wpt/css_grid/stretch-grid-item-text-input-overflow` got worse at 1x on
`next` (3,696 to 4,464 px) while its reference improved (3,696 to 756). The
page stretches an `input` (`appearance: none`) with margins in a 100x50
grid. With `overflow: auto`, `scroll` or `hidden` Div shrank the input to
8 px tall; Chrome keeps it 19 px tall, as with `overflow: visible` or
`clip` (measured from the census Chrome frame: the input's top and bottom
borders at rows 82 and 97, Div's at 82 and 89). The page's title states
the rule: stretching rules for scroll containers don't apply to `input`.

Div lays out form controls as replaced boxes, and a replaced box whose
computed `overflow` clips got a zero automatic minimum, as a scroll
container would.

## Change

A form control's automatic minimum stays content-based whatever its
`overflow`. Other replaced boxes keep the computed-value rule.

## Verification

- Linux: div-layout lib 784 passed; rustfmt clean on solver.rs.
- Subset check of f140a7d7 against 034d2b91, 9,900 comparisons (every
  css_grid and css_flexbox page and every id with `input`, four scales;
  report `/home/nero/div-out/census/subset/1225-220200-fid-alignbase`):
  4 better, none worse. stretch-grid-item-text-input-overflow goes 4,464
  -> 756 at 1, 3,022 -> 936 at 1.25, 3,654 -> 1,134 at 1.5 and 7,960 ->
  2,296 at 2, the same as its reference (the background gap below). Subset
  check, not a census.

## Remaining (named gaps found on the same pages)

- The same page and its reference still differ because Div paints no
  background on an `appearance: none` text input; Chrome paints the UA
  `field` colour (white), which hides the grid border under the input. The
  ported pages carry the control's UA borders but not that background
  (owner: the WPT porter's form-control UA styles,
  `tools/wpt/port_wpt.py`). Fixing it changes every ported page with such a
  control; css_grid's committed builders already differ from what its
  porter produces, so that re-port needs its own change.
- grid-items_grid-minimum-size-grid-items-008 (worse at 1.25, 15,907 to
  21,507 px) and grid-in-table-cell-with-img: the support image is missing
  in both the Chrome frame and Div's render; the difference is the broken
  image icon and alt text (Div lays the alt text on one line, Chrome wraps
  it). Owner: div-paint/engine broken-image rendering.
- firefox-bug-1881495 (and -ref): Div's boxes are about twice Chrome's; the
  page's `font: 30px/1 Ahem` takes effect in Div but apparently not in the
  Chrome frame (Ahem loaded through a stylesheet link the capture may not
  serve). Not investigated further; small change between the two `next`
  measurements.
- alignment_grid-align-baseline-table-002 and the line-clamp-001 to -003
  pages: already far from Chrome (9,000 to 104,000 px); the changes between
  measurements are a few percent either way. Not investigated.
