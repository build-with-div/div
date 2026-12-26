# Small native buttons above scale 1 (26 December 2026)

Branch `fidelity/small-button-theme`, on `next`. Subsystem: paint (`div-paint`,
`paint_direct_native_button_theme`).

## Problem

The census on `next` b823d0ee (kit next-head-3) showed WPT `css/css-flexbox/button-column-wrap-crash.html` worse at
1.5 (96 -> 122 px) and 2 (97 -> 220 px), and `css/css-break/flexbox/button-in-multicol-crash.html` worse at 2
(17 -> 60 px), than in next-pair-2. A subset bisect over the merges in between put the change in `big/regressions`
(65a59566), whose commit "native buttons keep their look at other display scales" turned on the direct button
theme at scales other than 1. That painter returned without drawing anything when the snapped box was under five
CSS pixels across or down, so the 4 CSS px high buttons on these pages lost their whole look; Chrome draws the full
button there (a 6 and 8 device px high box).

## What Chrome does (black box)

Probed with the pinned Linux Chrome (sha256 0ba87684...), `--force-device-scale-factor`, in an offline namespace:
absolutely positioned `<button>`s without padding, 14 px wide and 2 to 8 px high, and 14 px high and 3 to 6 px wide,
at 1, 1.25, 1.5 and 2. In device pixels of the snapped border box:

- under 5 px across or down: the box is filled with the face colour (239) only, without line or rounded corners;
- 5 px or more both ways: the usual look, line and rounded corners, also at 5 px.

Script and output: `F:\div-out\fidelity\lost-work\exp\exp_smallbutton.py`, `smallbutton.txt` (not part of the
branch).

## Change

`paint_direct_native_button_theme` (used at scales other than 1) applies the cut-off in device pixels and fills the
snapped box with the face colour below it, instead of drawing nothing below five CSS pixels.

## Verification

- Subset check against `next` ef6e722d, 146 pages (every expanded page with a button, scroll button or button-like
  input, plus the control pages of `ctl-tests.txt`) at all four profiles, not a census result:
  `button-column-wrap-crash` and `flexbox/button-in-multicol-crash` now exact at 1.25 and 2 (68 -> 0, 220 -> 0,
  16 -> 0, 60 -> 0) and better at 1.5 (122 -> 16, 32 -> 13); none worse.
  `python C:/div-out/swarm/bin/subset.py fid-btnsmall --base next --tests-file F:/div-out/fidelity/lost-work/btn-check.txt`
- Linux `div-paint` lib: 308 passed. divui (feature `testing`) `native_control_scales`, `element_pages`,
  `native_controls_oracle`, `ua_form_controls_oracle`, `native_control_geometry`: 16, 1, 3, 2 and 5 passed (Linux).

## Remaining

The scale-1 path keeps its own cut-off (a ring only from 6 px), while Chrome draws the ring from 5 px; no page in
the census has a 5 px button at scale 1, so it is left alone. The scroll-button worsenings of next-head-3
(`scroll-markers_scroll-buttons-*`, 1 to 23 px) come from the same merge but are not this cut-off.
