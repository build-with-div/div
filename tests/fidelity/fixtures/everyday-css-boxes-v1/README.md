# everyday-css-boxes-v1

Where pinned Chromium puts the boxes of everyday CSS: 30 small trees with
`zoom`, 3D scenes, `transform-box`, `clip-path`, `field-sizing` and boxes from
`::before` and `::after`.

- `cases.json`: the input. `tree` has `[tag, attributes, children or text]`
  for each element, `sheet` the author rules, `points` where to hit.
- `chromium-linux.json`: for each element in document order its bounding
  client rectangle and its offset and client sizes; for each point the number
  of the element there, -1 for the page.
- `div-gaps.json`: the cases that differ in Div and why. The test fails when
  the list is out of date in either direction.

`crates/divui/tests/everyday_css_boxes.rs` compares them. Text has no size
(`font-size: 0` with `letter-spacing`), so no font decides a width.

## Provenance

- Chromium: the pinned Linux Chrome-for-Testing 147.0.7727.50 (binary sha256
  `0ba87684df0afc11faaea40ac57bd2f1d68b67191443b38215a36b90e6f08848`), device
  scale 1, a 640x360 viewport.
- Run on 25 December 2026 by
  `tools/qualification/capture_everyday_css_boxes_oracle.py` in a loopback-only
  network namespace. Two runs were byte-identical.
