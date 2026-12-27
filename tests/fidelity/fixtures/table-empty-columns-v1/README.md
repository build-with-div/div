# table-empty-columns-v1

Where pinned Chromium puts the cells of tables with columns that no cell
starts in: 81 small trees with a `colspan` larger than the table, spans over
the same columns, `<col>`s with and without a width behind the last cell, both
table layouts, both directions, a vertical table, row spans and collapsed
borders. All but the collapsed ones have 10px of border spacing.

- `cases.json`: the input. `tree` has `[tag, attributes, children]` for each
  element.
- `chromium-linux.json`: for each element in document order its bounding
  client rectangle and its offset and client sizes.

`crates/divui/tests/table_columns_oracle.rs` compares the rectangles. Text has
no size (`font-size: 0`); inline blocks stand for the contents, so no font
decides a width.

## Provenance

- Chromium: the pinned Linux Chrome-for-Testing 147.0.7727.50 (binary sha256
  `0ba87684df0afc11faaea40ac57bd2f1d68b67191443b38215a36b90e6f08848`), device
  scale 1, a 640x360 viewport.
- Run on 27 December 2026 by
  `tools/qualification/capture_everyday_css_boxes_oracle.py --fixtures
  table-empty-columns-v1` in a loopback-only network namespace. Two runs were
  byte-identical (sha256
  `b648b38864c33502dd61f3b15d98b0a27a4680e9ee9a58487a29e4e92f6093cb`).
