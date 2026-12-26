# A transformed box paints at its offset rounded to device pixels (26 December 2026)

Branch `fidelity/transform-offset-rounding`, on `next`. Subsystem: paint (`div-paint`, `paint_fragment_contents`).

## Problem

WPT `css/css-break/transform-*` differ from Chrome at 1.25 and 1.5 by a column or row of half-covered pixels:
the transformed content in Chrome sits half a device pixel away from Div's (for example `transform-012` at 1.25,
a box rotated by 180 degrees at x = -37.5 device px, whose green edge Chrome draws at 150.5 and Div at 149.5).

## What Chrome does (black box)

Probed with the pinned Linux Chrome (sha256 0ba87684...), `--force-device-scale-factor`, in an offline namespace.
An absolutely positioned box (40 x 20 px, then 40.5 x 20.5 px so that keeping or rounding the offset gives
different edges) at left and top 10.3 to 10.7 and 50.3 to 50.7 px, at 1 and 1.25, with translations, scale(1),
rotate(0deg), scaleX/scaleY/scale by 2, 1.5, -1 and 1.0001, rotate(90deg), rotate(180deg), skewX(10deg), and some
of these with `will-change: transform`. Measured edges in device px, with coverage, on both axes:

- On an axis that a scale-and-translate matrix leaves at scale 1 (translations, scale(1), the other axis of
  scaleX(2)), Chrome paints the box at its exact offset, snapped there, and then applies the transform.
- On an axis the matrix scales or flips, and on both axes of a skew or rotation, Chrome paints the box at its
  offset rounded to whole device pixels and transforms around that box.
- With `will-change: transform` both axes are rounded, whatever the transform.

Div used the exact offset everywhere, so a rotated or scaled box at a fractional offset had its edges half a
pixel away. Scripts and output: `F:\div-out\fidelity\lost-work\exp\exp_transform_snap{,2,3,4}.py` and `.txt`
(not part of the branch). The same cases rendered by Div through an engine test (not committed,
`transform_snap_probe.rs` there) match Chrome on all 84 compared cases after the change.

## Change

`paint_fragment_contents` rounds the fragment's absolute offset, per axis by that rule, when the fragment's own
transform applies, before the transform is built and before the box and its subtree are painted.

## Verification

- Subset check of every census page at all four profiles (28,216 comparisons) against `next` 3df25f4c (report
  `1225-192934-fid-svgedge`, a subset check, not a census result): 15 now exact, 9 better, none worse, nothing
  lost. Now exact: css-break transform-000 to -005 at 1.5, transform-000 to -002, -006, -006-ref, -008-ref,
  -009-ref and -017 at 1.25, transform-009-ref at 2. An earlier version that rounded both axes for every
  transform lost 10 exact rows (static-position inline-level absolute boxes with translateX(-100%) and
  overflow-clip-transform-001 at 1.25); the per-axis rule came from probing those.
- Linux: `div-paint` library tests 308 passed; `div-engine` root_zoom 9 passed; `divui --features testing`
  element_pages 16 passed.
- `rustfmt --check` on painter.rs: no diff in this change (it reports the existing spin_button.rs diff only).

## Remaining

Other css-break transform pages at 1.25 (transform-003 to -005, -007, -020, -021) still differ; not
investigated here.
