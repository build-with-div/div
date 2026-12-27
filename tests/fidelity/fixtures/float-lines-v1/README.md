# float-lines-v1

Where pinned Chromium puts lines beside floats that have no outer height, and
beside the same floats with one pixel: 29 small trees. A float without height
inside a line, at its top, at its bottom, at the start of the page, behind a
tall float, on both sides, with and without room for the line beside it, and
beside a box with `overflow: hidden`.

What the record shows: a float without height shortens the lines whose top is
above it and whose bottom is below it, and leaves a line alone whose top or
bottom it is at.

- `cases.json`: the input. `tree` has `[tag, attributes, children]` for each
  element.
- `chromium-linux.json`: for each element in document order its bounding
  client rectangle and its offset and client sizes.

`crates/divui/tests/table_columns_oracle.rs` compares the rectangles. Text has
no size (`font-size: 0`); inline blocks stand for the words, so no font decides
a width.

## Provenance

- Chromium: the pinned Linux Chrome-for-Testing 147.0.7727.50 (binary sha256
  `0ba87684df0afc11faaea40ac57bd2f1d68b67191443b38215a36b90e6f08848`), device
  scale 1, a 640x360 viewport.
- Run on 27 December 2026 by
  `tools/qualification/capture_everyday_css_boxes_oracle.py` with
  `--fixtures float-lines-v1`,
  in a loopback-only network namespace. Two runs were byte-identical
  (`chromium-linux.json` has sha256
  `ded914f0b98cf801877b429faaa3f0ec3930610ae5ffd2540c4413c875b4e0e4`).
- The cases are the project's own. Chromium is the oracle only: none of its
  source was read.
