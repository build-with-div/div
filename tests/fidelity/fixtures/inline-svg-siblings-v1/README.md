# inline-svg-siblings-v1

The box of an outer `svg` that shares its container with another box: 23
pairs (a `viewBox` alone beside narrow and wide boxes, with limits, edges,
`flex` values, sizes and size containment) in 14 containers (rows and columns
of flex items, grids, a block and an inline block), 322 boxes.

What the record shows: an `svg` with only a ratio enters a flex row with the
whole width of the container and shrinks from there. A `max-width` limits it
only when the room is shared, a `max-height` before that.

- `cases.json`: the input. A container is a style, or a list of nested ones.
- `chromium-linux.json`: for each pair the first `svg`'s place and size
  relative to its container, and the container's height.

`crates/divui/tests/inline_svg_oracle.rs` compares them. `SIBLING_GAPS` there
names the six boxes that differ.

## Provenance

- Chromium: the pinned Linux Chrome-for-Testing 147.0.7727.50 (binary sha256
  `0ba87684df0afc11faaea40ac57bd2f1d68b67191443b38215a36b90e6f08848`), device
  scale 1.
- Run on 27 December 2026 by
  `tools/qualification/capture_inline_svg_oracle.py` with
  `--fixtures inline-svg-siblings-v1`,
  in a loopback-only network namespace. Two runs were byte-identical
  (`chromium-linux.json` has sha256
  `06b1aa8aee629ad216afe6baa1217299b18e2b4c3180fc892d7f1376281ded55`).
- The cases are the project's own. Chromium is the oracle only: none of its
  source was read.
