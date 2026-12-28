# marquee-box-v1

Where pinned Chromium puts empty `marquee` elements: 12 small trees with one
between other boxes, with edges, a width or a maximum width, `display: block`,
`overflow: visible`, beside a float, and in a float, a flex container, columns
and a container without width. Their contents move and are not recorded.

- `cases.json`: the input. `tree` has `[tag, attributes, children]` for each
  element; `browser_style` tells Div's test to use the browser style preset.
- `chromium-linux.json`: for each element in document order its bounding
  client rectangle and its offset and client sizes.

`crates/divui/tests/table_columns_oracle.rs` compares the rectangles and names
the one case that differs.

## Provenance

- Chromium: the pinned Linux Chrome-for-Testing 147.0.7727.50 (binary sha256
  `0ba87684df0afc11faaea40ac57bd2f1d68b67191443b38215a36b90e6f08848`), device
  scale 1, a 640x360 viewport.
- Run on 27 December 2026 by
  `tools/qualification/capture_everyday_css_boxes_oracle.py` with
  `--fixtures marquee-box-v1`,
  in a loopback-only network namespace. Two runs were byte-identical
  (`chromium-linux.json` has sha256
  `03da426fed8fe4d0f1aa0f580d1a0602f3e764c72dedd10774155a336b2d7374`).
- The cases are the project's own. Chromium is the oracle only: none of its
  source was read.
