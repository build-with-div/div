# table-collapsed-columns-v1

Where pinned Chromium puts the boxes of tables with collapsed borders and more
`<col>`s than cells: 112 small trees with plain, bordered, hidden and wide
columns and groups in, partly in and behind the columns of the cells, for both
table layouts, both directions and a vertical table.

- `cases.json`: the input. `tree` has `[tag, attributes, children]` for each
  element.
- `chromium-linux.json`: for each element in document order its bounding
  client rectangle and its offset and client sizes.

`crates/divui/tests/table_columns_oracle.rs` compares the rectangles. Text has
no size (`font-size: 0`); inline blocks stand for the contents, so no font
decides a width.

## Provenance

- Chromium: the pinned Linux Chrome-for-Testing 147.0.7727.50 (binary sha256
  `c420d9a2b7e560715aedf1641c8950b68bc1cbf94aa53027d63c4ca3861658f0`), device
  scale 1, a 640x360 viewport.
- Run on 27 December 2026 by
  `tools/qualification/capture_everyday_css_boxes_oracle.py --fixtures
  table-collapsed-columns-v1` in a loopback-only network namespace. Two runs
  were byte-identical (sha256
  `c420d9a2b7e560715aedf1641c8950b68bc1cbf94aa53027d63c4ca3861658f0`).
