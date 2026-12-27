# Layout in device pixels

24 December 2026. Design and decision: [RFC 0011](../alpha/rfcs/0011-device-pixel-layout.md).

Above a device scale of 1, a document is now styled in CSS pixels and laid out,
hit tested and painted in the display's device pixels, as real-zoom Chromium
does. The device scale is the document's root zoom. Public values stay in CSS
pixels, and at scale 1 nothing is multiplied.

## Where it is

- `div-style/src/zoom.rs` multiplies a computed style's lengths.
- `div-dom` keeps the computed style beside the used one when the zoom is not 1.
- `div-engine/src/zoom.rs` holds the conversions the public functions use.
- `div-paint/src/theme_zoom.rs` sizes the native controls' own parts.

## Measured

Subset check of `css_sizing` (606 pages; not a census result), base cece46e2, run
before the last changes to how public rectangles, sizes and offsets are read back:

| Profile | Exact before | Exact now |
| --- | ---: | ---: |
| 800x600 at 1 | 593 | 593, every frame byte-identical |
| 375x667 at 2 | 529 | 580 |
| 1280x720 at 1.25 | 349 | 563 |
| 1920x1080 at 1.5 | 407 | 563 |

No page that was exact is lost. Four that already differed differ in more pixels:
`fit-content-block-size-abspos`, `-fixedpos` and `-fixedpos-ref` at 1.5 (dotted
borders), and `thin-element-render` at 2.

Recorded Chromium frames and values, all at real zoom:

- Fractional box edges, Linux: all ten differing frames at 1.25 and 1.5 are exact.
- Text in opacity groups, Linux: nine of the twelve differing frames above
  scale 1 are exact. The others, on one page, also differ at scale 1.
- Rounded clips, Linux: the four pages that differed only at 1.25 are exact there.
- Web-font rows: every row is exact on Windows at 1 and 2. On Linux 11 of the 14
  gaps close, three stay and two rows at 1.5 that were exact now differ.
- Scroll metrics, wheel limits and resize observation have Chromium's values at
  every recorded scale, and so has keyboard scrolling except for the two gaps its
  test already listed (`overscroll-behavior`, `edit-caret-reveal`).

## Named gaps

- `web-font-descent-move`: Geist and Geist Mono 16px at 1.5 and 2 and Inter 13px at
  2 on Linux. These are the rows whose descent rounds down in device pixels.
- `em-line-height-rounding`: 2.5lh of a 1.5em line height at 1.25 is 1/64 device
  pixel short.
- `windows-atomic-word-y`: the y of one word on Windows is 0.33 to 1.6 px off at
  1.25, 1.5, 2 and 3. The cause is not established.
- `emulated-scale-values` and `layout-unit-values` (item G): engine tests whose
  expected values above scale 1 count CSS pixels in the layout, or were recorded
  with an emulated scale. They now run at 1 and 2, or at 1 only, so they no
  longer cover the scales left out.
- Canvas (item I): the pages still listed in `canvas_element_pixels.rs`.
- The four worse pages above: dotted borders (item B), thin lines (item F).

## Follow-ups

Items A to I of the RFC. Also to clean up:

- The painter's device-scale branches are unused above scale 1 and still there.
- A scale change restyles and lays out everything, and every node keeps a second
  style above scale 1.
- The line width of native controls (whole device pixels, rounded down) follows
  CSS Values 4 and has not been compared with captured controls (item E).

## Sources

Original work. CSS Values and Units 4, "snap a length as a border width". The
rounding of scrollbars, scroll offsets, rectangles and observed box sizes comes
from the recorded Chromium 147.0.7727.50 values in `scroll-metrics-v1`,
`keyboard-scroll-v1`, `wheel-limit-v1` and the document-element resize-observer
fixture under `tests/fidelity/fixtures`.

## The tests that ran at several scales

22 tests in other files expected scale 1 values at every scale. Their boxes were
captured in pinned Chromium at 1, 1.25, 1.5, 1.75, 2 and 3 (`device-pixel-boxes-v1`,
`tools/qualification/capture_device_pixel_boxes_oracle.py`), and they now expect
the recorded values, without a tolerance:

- Rectangles at 1.75 are products with the scale's single precision reciprocal,
  in Chromium as in Div: 50.000003814697266 for 50.
- Borders, scrollbars and scroll offsets are whole device pixels, so a box, a
  textarea or an effect's progress can differ from scale 1.
- The clock of a scroll timeline counted whole microseconds in CSS pixels. It
  counts them in device pixels now: progress at offset 50 of 100 at 1.25 is 0.504,
  as recorded, and was 0.50375.

- A px range from a style sheet is in CSS pixels. Chromium takes the px of a
  script's `rangeStart` as device pixels, so 10px to 60px gives another progress
  at each scale; Div's Rust API follows the style sheet.

Seven neighbouring timeline tests changed too: one takes recorded values, one is
new, and five check milliseconds (Div's own unit for progress) or 1/64 pixel
rounding in CSS pixels, and run at 1 and 2.

New gap `windows-control-widths` (item E): on Windows the two tests of `size` and
`cols` run up to 1.5. From 1.75 the recorded widths use the unrounded average
width of the Linux font, and nothing is recorded on Windows. The text widths of
`native_text_style_inheritance.rs` are not recorded on Windows either.
