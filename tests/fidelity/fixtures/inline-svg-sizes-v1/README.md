# inline-svg-sizes-v1

The box of an outer `svg` in more containers than `inline-svg-v1` has: 40
`svg` elements (sizes from attributes, styles, `viewBox` alone, `aspect-ratio`,
minimum and maximum sizes, percentages, zero sizes, size containment) in 30
containers (blocks, floats, positioned boxes, inline blocks, rows and columns
of flex items, grids, tables and vertical text), 1,200 boxes.

- `cases.json`: the input. A container is a style, or a list of nested ones.
- `chromium-linux.json`: for each pair the `svg`'s place and size relative to
  its container, and the container's height.

`crates/divui/tests/inline_svg_oracle.rs` compares them. `SIZE_GAPS` there names
the one box that differs.

## Provenance

- Chromium: the pinned Linux Chrome-for-Testing 147.0.7727.50 (binary sha256
  `0ba87684df0afc11faaea40ac57bd2f1d68b67191443b38215a36b90e6f08848`), device
  scale 1.
- Run on 27 December 2026 by
  `tools/qualification/capture_inline_svg_oracle.py` with
  `--fixtures inline-svg-sizes-v1`,
  in a loopback-only network namespace. Two runs were byte-identical
  (`chromium-linux.json` has sha256
  `421fb607ec101132a7301f0e38641bc5c15de8b30f315f468f8e3b46aaabebf3`).
- The cases are the project's own. Chromium is the oracle only: none of its
  source was read.
