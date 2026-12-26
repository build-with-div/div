# Native button and text field corners use a whole-pixel radius (26 December 2026)

Branch `fidelity/theme-corner-radius`, on `next`. Subsystem: paint (`div-paint`, `theme_zoom.rs` and the two
direct theme painters in `painter.rs`).

## Problem

WPT `css/css-multicol/multicol-span-all-button-*` (and their references) differ from Chrome at 1.25 by 7 pixels
at each corner of the native button (gray deltas up to 33), and by single levels at 1.5. Div drew the frame with
a corner radius of two CSS pixels zoomed, 2.5 device pixels at 1.25.

## What Chrome does (black box)

Probed with the pinned Linux Chrome (sha256 0ba87684...), `--force-device-scale-factor`, in an offline namespace:
a 40 x 24 px `<button>` and `<input>` at 1, 1.25, 1.5, 1.75, 2 and 3, top-left corner pixels. The button corner at
1.25 is pixel for pixel the 1x corner, and 1.75 is the 1.5 corner; the aliased text field corner behaves the same.
So the radius is two CSS pixels zoomed and rounded down to whole device pixels (2, 2, 3, 3, 4, 6). Scripts and
output: `F:\div-out\fidelity\lost-work\exp\exp_buttoncorner.py`, `exp_inputcorner.py` and their `.txt` (not part
of the branch).

## Change

`theme_zoom::frame_corner_radius` returns the rounded-down radius; the direct button and text field theme
painters use it in place of the exact zoomed radius. Which boxes get the native look is unchanged.

## Verification

- Subset check against `next` 255159a0 on the 103 census pages with a button, input, textarea or select (plus
  earlier button pages), all four profiles (report `1225-194321-fid-btncorner`, a subset check, not a census
  result): 4 now exact, 25 better, 3 changed with the same count, 2 worse. The two worse rows,
  `select-element-zero-height-001-ref` and `scroll-markers-inside-select-crash` at 1.25, gain 2 pixels each:
  their select box already sits a row away from Chrome's, and the corner pixels of that misplaced box changed.
  The button pages keep single-level antialiasing differences at the corners (for example 150 against 151).
- Linux: `div-paint` library tests 309 passed; `divui --features testing` element_pages 16, native_control_geometry
  5, native_control_scales 1, native_controls_oracle 3, ua_form_controls_oracle 2, all passed.
- `rustfmt --check` on the two changed source files.

## Remaining

The select box's own one-row offset at 1.25 (select-element-zero-height and scroll-markers select pages) is not
addressed here.
