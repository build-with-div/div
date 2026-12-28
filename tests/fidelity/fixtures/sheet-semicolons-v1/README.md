# sheet-semicolons-v1

Which rules of a style sheet pinned Chromium applies when a `;` stands between
rules, or a string breaks off at the end of its line: 25 small sheets. Each
gives the elements `a` to `d` the widths 10, 20, 30 and 40 pixels in a box of
100, so an element that is 100 pixels wide lost its rule.

- `cases.json`: the input. `sheet` is the style sheet, `tree` has
  `[tag, attributes, children]` for each element.
- `chromium-linux.json`: for each element in document order its bounding
  client rectangle and its offset and client sizes.

`crates/divui/tests/sheet_semicolons_oracle.rs` compares the widths.

## Provenance

- Chromium: the pinned Linux Chrome-for-Testing 147.0.7727.50 (binary sha256
  `0ba87684df0afc11faaea40ac57bd2f1d68b67191443b38215a36b90e6f08848`), device
  scale 1, a 640x360 viewport.
- Run on 28 December 2026 by
  `tools/qualification/capture_everyday_css_boxes_oracle.py --fixtures
  sheet-semicolons-v1` in a loopback-only network namespace. Two runs were
  byte-identical (sha256
  `2aa5e06578e1a27c91b00405e4d4d0f4cb2cfd673dd4743ef05764cfe6fecaea`).
