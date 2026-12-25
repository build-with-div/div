# percent-images-v1

Where pinned Chromium puts replaced boxes with percentage sizes, and how wide
the boxes around them get: 397 small trees. A `<canvas>` of 80 by 40 pixels
stands for an image. It has a percentage width or maximum width (CSS Sizing 3,
section 5.2.2) or limits on one of its sizes (CSS 2.2, section 10.4), and sits
in min-content, max-content and floating boxes, in cells, rows and row groups,
and in flex and grid containers. A few trees have form controls instead; their
natural sizes depend on fonts, so only boxes that don't show them are here.

- `cases.json`: the input. `tree` has `[tag, attributes, children]` for each
  element.
- `chromium-linux.json`: for each element in document order its bounding
  client rectangle and its offset and client sizes.

`crates/divui/tests/table_columns_oracle.rs` compares the rectangles and names
the cases that differ.

## Provenance

- Chromium: the pinned Linux Chrome-for-Testing 147.0.7727.50 (binary sha256
  `0ba87684df0afc11faaea40ac57bd2f1d68b67191443b38215a36b90e6f08848`), device
  scale 1, a 640x360 viewport.
- Run on 25 December 2026 by
  `tools/qualification/capture_everyday_css_boxes_oracle.py --fixtures
  percent-images-v1` in a loopback-only network namespace. Two runs were
  byte-identical.
