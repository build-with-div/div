# stretch-boxes-v1

Where pinned Chromium puts boxes with `width: stretch`: 57 small trees. Inline
blocks, inline tables, and inline and block-level flex and grid containers,
with limits, edges, margins and `box-sizing`, in lines, inline boxes, floats,
flex items, table cells, columns, positioned boxes and vertical text.

- `cases.json`: the input. `tree` has `[tag, attributes, children]` for each
  element.
- `chromium-linux.json`: for each element in document order its bounding
  client rectangle and its offset and client sizes.

`crates/divui/tests/table_columns_oracle.rs` compares the rectangles;
`STRETCH_GAPS` there names the trees that differ. Text has no size
(`font-size: 0`).

## Provenance

- Chromium: the pinned Linux Chrome-for-Testing 147.0.7727.50 (binary sha256
  `0ba87684df0afc11faaea40ac57bd2f1d68b67191443b38215a36b90e6f08848`), device
  scale 1, a 640x360 viewport.
- Run on 27 December 2026 by
  `tools/qualification/capture_everyday_css_boxes_oracle.py` with
  `--fixtures stretch-boxes-v1`,
  in a loopback-only network namespace. Two runs were byte-identical
  (`chromium-linux.json` has sha256
  `1462614aad080f94c8ccfe54255fa4057da2d31d5967a977a6b52b55bf44686e`).
- The cases are the project's own. Chromium is the oracle only: none of its
  source was read.
