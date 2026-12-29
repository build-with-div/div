# ratio-images-v1

Where pinned Chromium puts images of an SVG file with only a `viewBox`: 53 small
trees.

- `row-*`, `col-*`, `rowh-*`, `colh-*`, `rows-*` and `cols-*`: 42 images with a
  `flex-basis` in rows and columns, with and without a height, stretched or at
  the start (`rows`, `cols`). Their automatic minimum is the size they have in
  the room of the container.
- `cell-*`, `cells-*`, `row-baseline-*` and `inline-block-abs`: images and boxes
  that float or are out of flow in table cells, flex items and an inline block.
  They give those no baseline, so no height either.

- `cases.json`: the input. `tree` has `[tag, attributes, children]` for each
  element; `browser_style` tells Div's test to use the browser style preset.
- `chromium-linux.json`: for each element in document order its bounding
  client rectangle and its offset and client sizes.

`crates/divui/tests/table_columns_oracle.rs` compares the rectangles;
`RATIO_GAPS` there names the tree that differs.

## Provenance

- Chromium: the pinned Linux Chrome-for-Testing 147.0.7727.50 (binary sha256
  `0ba87684df0afc11faaea40ac57bd2f1d68b67191443b38215a36b90e6f08848`), device
  scale 1, a 640x360 viewport.
- Run on 27 December 2026 by
  `tools/qualification/capture_everyday_css_boxes_oracle.py` with
  `--fixtures ratio-images-v1`,
  in a loopback-only network namespace. Two runs were byte-identical
  (`chromium-linux.json` has sha256
  `2c26afb5f3fddf60e202f7d376927a73f337e1ea404261a430542b5df3b882ac`).
- The cases are the project's own. Chromium is the oracle only: none of its
  source was read.
