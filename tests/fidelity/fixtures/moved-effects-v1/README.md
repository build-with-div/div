# moved-effects-v1

What a move in the tree does to a CSS transition or animation of an element's
width that is halfway, in pinned Chromium: `appendChild`, `insertBefore` and
`moveBefore`, inside the parent and into another one. Twelve cases.

- `chromium-linux.json`: `sheet` is the style sheet. Each result has the widths
  of the element and of a child that inherits its width `before` the move,
  right `after` it and `later`, after the next frames, how many effects are
  left (`running`), and the names of the events in order.

`crates/divui/tests/moved_effects_oracle.rs` makes the same moves.

## Provenance

- Chromium: the pinned Linux Chrome-for-Testing 147.0.7727.50 (binary sha256
  `0ba87684df0afc11faaea40ac57bd2f1d68b67191443b38215a36b90e6f08848`).
- Run on 28 December 2026 by
  `tools/qualification/capture_moved_effects_oracle.py` in a loopback-only
  network namespace. Two runs were byte-identical (sha256
  `827e9650df4763c95179e43ad0dcd40fc63e3689c3f964020ad6cc4ed349183b`).
