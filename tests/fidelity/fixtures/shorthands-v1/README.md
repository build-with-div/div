# shorthands-v1

What pinned Chromium computes for 27 CSS shorthands, and for `grid-row` and
`grid-column`, which Div keeps as longhands: 1279 valid, invalid, partial,
repeated, case-varied and `var()` values, and 117 blocks where the order of
the declarations decides or a longhand stands alone.

- `cases.json`: the input. `context` is the parent's `style`; `base` comes
  before each value in the element's own, so a reset shows.
- `chromium-linux.json`: the result. For each shorthand, its longhands, what
  they compute to after `base`, and one row per value: the value, whether
  Chromium accepts it, and the longhands after it. For each block, the
  longhands that differ from `defaults`.
- `div-gaps.json`: the cases Div reads otherwise, with the reason. The tests
  fail when it is out of date in either direction.

`crates/divui/tests/shorthands_oracle.rs` compares computed styles, and
`crates/div-macros/tests/shorthands_oracle.rs` checks that `style!` and
`stylesheet!` read every case as the `style` attribute does.

## Provenance

- Chromium: the pinned Linux Chrome-for-Testing 147.0.7727.50 (binary sha256
  `0ba87684df0afc11faaea40ac57bd2f1d68b67191443b38215a36b90e6f08848`), device
  scale 1, a 640x360 viewport.
- Run on 25 December 2026 at 01:23 UTC by
  `tools/qualification/capture_shorthands_oracle.py` in a loopback-only network
  namespace. Two runs were byte-identical.
- sha256 of the inputs: `cases.json` `a7f4ecf65deab3299ba984d541767b047877b9ae605bef400efe7d4e31caed3f`,
  the script `d4445f4e6c9d353f32904778a84dcfe9fc57448a785efa87e6f139326257bb1f`,
  `capture_document_root_oracle.py` `dec7c2a1cc7e1ffa148aa5894a2748808da060d0f6cf12fd170dcdf1112a5a8e`,
  `run_all_pixel_comparisons.py` `fe1821683328af3520f0582d182a65a791a220fee56b507ec0f7db207b92ce19`.
- sha256 of `chromium-linux.json`: `c3a7a7f179511f664880fdbcfc95a7cb827b3e6e05b04d2167f8d1ee97268c55`.

The target has no box, so the results are computed values and depend on no
font. The one exception is the initial `font-family`, which is the platform's.
