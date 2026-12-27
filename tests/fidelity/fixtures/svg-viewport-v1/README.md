# svg-viewport-v1

What an outer `svg` leaves to see of content that is larger than it, and where
a pointer hits it: 60 small pages. They have `overflow` in one axis and in
both, `overflow-clip-margin` with each box, rounded corners, borders and
padding, paint containment, transforms, a nested `svg`, and `display: contents`
on and in an `svg`.

- `cases.json`: the markup of each page and their common style.
- `<case>@<scale>.png`: the page at device scales 1, 1.25 and 2 (real zoom).
- `chromium-linux.json`: the client rectangles of the elements with an id, and
  the id of the element hit at every tenth pixel.

`crates/divui/tests/svg_viewport.rs` compares the pixels, the hits and, for
`display: contents`, the rectangles. `PIXEL_GAPS` and `HIT_GAPS` there name
what differs. Shapes only: no font decides a pixel.

## Provenance

- Chromium: the pinned Linux Chrome-for-Testing 147.0.7727.50 (binary sha256
  `0ba87684df0afc11faaea40ac57bd2f1d68b67191443b38215a36b90e6f08848`), a
  140x110 viewport.
- Run on 27 December 2026 by
  `tools/qualification/capture_svg_embedded_oracle.py` with
  `--fixtures svg-viewport-v1`,
  in a loopback-only network namespace. Two runs were byte-identical
  (`chromium-linux.json` has sha256
  `26ac34345358011c2434739bc689d42f3d14a9f918e2ecccf7802be34c985bdd`).
- The cases are the project's own. Chromium is the oracle only: none of its
  source was read.
