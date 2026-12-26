# 25 December 2026 — Line clamping

- CSS `-webkit-line-clamp` activates only on a vertical legacy box. Display changes clear the legacy display state, and the prefixed value accepts positive counts and `none`.
- AlertTitle uses its recorded one-line limit. CardTitle has an optional line count; the recorded default CardTitle remains unclamped. A Card gallery section is ready to wire in.
- Evidence: `text-limits-v1` (Chrome 147.0.7727.50), including paint rows, grid placement and negative display cases; CSS Overflow 4, Line Clamping, for unprefixed `line-clamp` (not enabled in the pinned Chrome build).
- Windows: `cargo test -p divui --features testing --test text_limits` (3 passed); `cargo check -p div-components -p components-gallery` (gallery module registration pending). Full suite and census not run. Needs census: yes, text layout and paint.

## Sources

Original work.
