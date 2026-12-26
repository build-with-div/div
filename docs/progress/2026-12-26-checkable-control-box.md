# Check box and radio button: the box Chrome draws in (26 December 2026)

Branch `fidelity/checkbox-css-pixels`, on `fidelity/control-gaps-1x`. Subsystem: paint (`div-paint`,
`paint_checkable_control`).

## Problem

At 1.25 the column-flex box of WPT `css/css-flexbox/stretch-flex-item-checkbox-input.html` (and its radio twin)
still differed from Chrome after `fidelity/control-zoom` drew controls on the unrounded border box: Chrome drew a
61.25 px square (49 CSS px) in a 62.5 px box, starting on the next whole device pixel and cut one pixel short at the
bottom.

## What Chrome does (black box)

Probed with the pinned Linux Chrome (sha256 0ba87684...), `--force-device-scale-factor`, in an offline namespace,
reading the outline's edges from screenshots of absolutely positioned check boxes. 400 boxes at fractional offsets
and sizes at 1.25, 1.5, 1.75 and 2, and 70 boxes with slack in one direction at 1.25 to 3. The rule, in device
pixels:

1. Snap the border box: round each edge.
2. Floor each snapped side to whole CSS pixels (`floor(side / zoom) * zoom`).
3. The square's side is the smaller of the two; it is centred in that box, across exactly, and down to a quarter
   pixel with halves going down (slack 1.25 gives 0.75, 1.75 gives 1.0, 3.75 gives 2.0).
4. Drawing is clipped at the box's left and top plus the floored sides, rounded.

Every probe case matches, apart from boxes whose edges round differently because layout stores positions in 1/64 px
and my predictor used exact decimals (Div's layout does the same as Chrome there).

Scripts and output: `F:\div-out\fidelity\lost-work\exp\exp_checkbox*.py` (not part of the branch; the native-control
oracle `tests/fidelity/fixtures/native-control-boxes-v1` covers the layout box, not the painted square).

## Change

`paint_checkable_control` computes the item rectangle (clip) and the square by the rule above, in place of the
unrounded border box and its centred square.

## Verification

- Subset check against `fidelity/control-gaps-1x` (a5051384), 138 control pages (`ctl-tests.txt` patterns) at all
  four profiles, not a census result: `stretch-flex-item-checkbox-input` and its reference now exact at 1.25
  (544 -> 0); `stretch-flex-item-radio-input` and its reference better (549 -> 10); none worse.
  `python C:/div-out/swarm/bin/subset.py fid-cbcss --base a5051384 --tests-file F:/div-out/fidelity/lost-work/ctl-tests.txt`
- Windows and Linux: divui `native_control_scales`, `element_pages`, `native_control_geometry`,
  `native_controls_oracle`, `ua_form_controls_oracle` pass; Linux `div-paint` lib 308 passed.

## Remaining

The radio button at 1.25 keeps 10 pixels of antialiasing on its circle; not looked at. The quarter-pixel rounding
down the page was measured at scales whose slack is a multiple of 1/8 px only.
