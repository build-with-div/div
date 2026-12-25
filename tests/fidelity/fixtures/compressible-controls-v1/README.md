# Controls with a percentage width

What form controls and a `<canvas>` with a percentage in `width` or `max-width`
contribute to the box around them: 630 small trees. Fourteen elements, each
with nine sizes, stand in an item of a grid, an item of a flexbox, a table cell
and a float that have 1px of room, and in a float that has 600px. The browser's
own style sheet applies.

In Chromium 147 a percentage maximum compresses the canvas and no control. A
percentage width compresses text, number and file inputs, sliders, drop-downs
and text areas to the lengths in it, progress bars and meters to nothing, and a
color input to the edges around its swatch. Date inputs, checkboxes and buttons
keep their natural width.

The natural widths depend on the fonts, so the test compares those cases with
Div's own natural width. `cases.json` holds the trees and `chromium-linux.json`
the boxes, captured twice with the same result:

```sh
python3 tools/qualification/capture_everyday_css_boxes_oracle.py \
  --chrome PATH_TO_PINNED_CHROME --fixtures compressible-controls-v1 --output DIR
```

`crates/divui/tests/compressible_control_sizing.rs` reads both.

## Provenance

- Chromium: the pinned Linux Chrome-for-Testing 147.0.7727.50 (binary sha256
  `0ba87684df0afc11faaea40ac57bd2f1d68b67191443b38215a36b90e6f08848`), device
  scale 1, a 640x360 viewport.
- Run on 25 December 2026 in a loopback-only network namespace.
