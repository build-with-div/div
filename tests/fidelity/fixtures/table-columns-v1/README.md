# table-columns-v1

Where pinned Chromium puts tables, their rows, cells and contents: 354 small
trees with lengths, percentages, `calc()`, minimum and maximum sizes on cells,
`<col>`s and tables, column spans, both table layouts, tables in flex, grid,
float and inline-block boxes, improper children, and row heights.

- `cases.json`: the input. `tree` has `[tag, attributes, children]` for each
  element.
- `chromium-linux.json`: for each element in document order its bounding
  client rectangle and its offset and client sizes.

`crates/divui/tests/table_columns_oracle.rs` compares the rectangles and names
the cases that differ. Text has no size (`font-size: 0`); inline blocks stand
for the contents, so no font decides a width.

## Provenance

- Chromium: the pinned Linux Chrome-for-Testing 147.0.7727.50 (binary sha256
  `0ba87684df0afc11faaea40ac57bd2f1d68b67191443b38215a36b90e6f08848`), device
  scale 1, a 640x360 viewport.
- Run on 25 December 2026 by
  `tools/qualification/capture_everyday_css_boxes_oracle.py --fixtures
  table-columns-v1` in a loopback-only network namespace. Two runs were
  byte-identical.
