# inline-svg-places-v1

The box of an outer `svg` that isn't placed by a line or by the alignment of
its container: 25 `svg` elements with a `viewBox` alone that float, are
positioned absolutely or have automatic margins, with limits, edges and a
height, in 21 containers (rows and columns of flex items, grids, blocks, inline
blocks, a float, a table cell and vertical text), 525 boxes.

What the record shows: such an `svg` is as wide as the room it has there, less
its margins, and its height follows from the ratio. Between a top and a bottom
inset it still takes its width from the room, not its height from the insets.

- `cases.json`: the input. A container is a style, or a list of nested ones.
- `chromium-linux.json`: for each pair the first `svg`'s place and size
  relative to its container, and the container's height.

`crates/divui/tests/inline_svg_oracle.rs` compares them. `PLACE_GAPS` there
names the boxes that differ.

## Provenance

- Chromium: the pinned Linux Chrome-for-Testing 147.0.7727.50 (binary sha256
  `0ba87684df0afc11faaea40ac57bd2f1d68b67191443b38215a36b90e6f08848`), device
  scale 1.
- Run on 27 December 2026 by
  `tools/qualification/capture_inline_svg_oracle.py` with
  `--fixtures inline-svg-places-v1`,
  in a loopback-only network namespace. Two runs were byte-identical
  (`chromium-linux.json` has sha256
  `7cd52f4f2b097187523a82035d4188e65d9308fd4d9a9a483b22a57148721815`).
- The cases are the project's own. Chromium is the oracle only: none of its
  source was read.
