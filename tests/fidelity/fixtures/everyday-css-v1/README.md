# everyday-css-v1

What pinned Chromium computes for the CSS an app developer writes: 1149
values of 230 properties, valid and invalid, and 82 blocks of declarations
that depend on each other (flow-relative properties in five writing modes and
both directions, dark colour schemes, individual transforms).

- `cases.json`: the input. `context` is the parent's `style`; each case is
  the element's own.
- `chromium-linux.json`: the result. For each value, `null` when Chromium
  drops it, or the computed values that differ from `defaults`. `blocks` has
  the same for each block.
- `div-gaps.json`: the cases Div reads otherwise, with the reason. The test
  fails when the list is out of date in either direction.

`crates/divui/tests/everyday_css_oracle.rs` compares computed styles.

## Provenance

- Chromium: the pinned Linux Chrome-for-Testing 147.0.7727.50 (binary sha256
  `0ba87684df0afc11faaea40ac57bd2f1d68b67191443b38215a36b90e6f08848`), device
  scale 1, a 640x360 viewport.
- Run on 25 December 2026 at 05:58 UTC by `tools/qualification/capture_everyday_css_oracle.py` in a
  loopback-only network namespace. Two runs were byte-identical.
- sha256 of the inputs: `cases.json`
  `cbc72c25d7d0856a167c806196156bb7b187cff3dcbca8bec953a0e737739622`, the
  script `d104fbc780b4739989c15350404ed31e39c9eb6148ed4cd6d24456068fd55be9`.
- sha256 of `chromium-linux.json`:
  `864110372aa2c87c2c39b31f276ee424cc164e178cf78d9c1d8a70bfbc867d3f`.

The target has no box: `transform` computes to `none`, and a border without a
style to no width. `1rlh` is the line height of the root's initial font.
