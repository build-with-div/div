# Auto scrollbars in fit-content sizes (26 December 2026)

Owner: engine, `crates/div-layout` (fidelity lane). Branch
`fidelity/scrollbar-fit-content`, based on `next` 668ecfab.

## Fault

A scroll container whose width comes from its content (a float, an
inline-block, an absolutely positioned box, a flex or grid item, an inline flex
container) left its auto vertical scrollbar out of that width. Its content then
lost 15 px to the scrollbar, overflowed sideways, and got a second, horizontal
scrollbar that Chrome does not show. Example: a float with
`overflow: auto; max-height: 100px` around a 100x300 block. Chrome: offset
115x100, client 100x100. Div on 668ecfab: offset 100x100, client 85x85.

## Measurement

Black-box capture in the pinned Chrome 147.0.7727.50 (sha256 0ba87684...),
Linux, inside `unshare --user --map-root-user --net` with only loopback, 800x600
at scale 1, 80 cases: 8 box kinds (float, inline-block, absolute, flex item in
a row and in a column, grid item, inline-flex, inline-grid) x `overflow`,
`overflow-x` and `overflow-y` with `auto` and `scroll`, content taller or wider
than the box, and vertical-lr. Two captures were identical. The scripts and
results are outside the repository in
`F:\div-out\fidelity\lost-work\exp\scrollfit` (`cases.py` 15a1a902...,
`chrome_scrollfit.py` b082705d..., `chrome.txt` b2f68cfe...).

On 668ecfab every `overflow: scroll` case and every horizontal scrollbar case
already matched. The failures were the auto vertical scrollbar in a horizontal
writing mode (all kinds except absolute, which has its own two-pass sizing,
and inline-grid), and the auto horizontal scrollbar of a vertical-lr box.

## Change

`scrollbars::intrinsic_insets` counted only `overflow: scroll` bars. It now also
counts the auto vertical scrollbar of a block or flex container in a horizontal
writing mode with `overflow-y: auto` and a fixed `height` or `max-height`, when
the container's max-content height is larger than that limit. The container's
own intrinsic sizes (`compute_intrinsic_block_sizes_impl`) add the same
scrollbar once at the end, through `with_predicted_vertical_scrollbar`, so its
parents (float, inline-block, flex, grid and shrink-to-fit sizing) see a width
with the scrollbar beside the content, as in Chrome.

## Verification

- New test `crates/div-engine/tests/auto_scrollbar_fit_content.rs`: the 64
  horizontal-mode cases with Chrome's numbers; all pass. On 668ecfab 12 of them
  fail.
- `div.py linux fid-scrollfit test -p div-layout --lib`: 784 passed.
- Subset check against 668ecfab (`css_overflow`, `css_flexbox`, `css_grid`,
  `css_sizing`, `html_dialog`, `css_position` and every id with `scroll`,
  15,520 comparisons in four profiles): no change in either direction. This is
  a subset check, not a census result.

## Named gaps (alpha.2)

- Vertical writing modes: the auto horizontal scrollbar of a vertical-lr box
  sized from its content is still left out (6 of the 16 vertical-lr cases:
  float, inline-block, absolute, flex items, grid item). Its inline size comes
  from another sizing path.
- The prediction uses only fixed `height`/`max-height`; a percentage limit
  against a definite containing block is not predicted.
