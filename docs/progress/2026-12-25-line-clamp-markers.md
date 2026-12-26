# 25 December 2026 — Line-clamp marker shorthand

- `line-clamp` sets both the line limit and the block-ellipsis marker, including a custom string or `no-ellipsis`; writing only the count resets the marker. The prefixed shorthand resets to the automatic marker.
- Evidence: CSS Overflow 4, Line Clamping and Block Overflow Ellipsis. The pinned Chrome build still does not recognize the unprefixed spelling by default.
- Windows: `cargo test -p divui --features testing --test text_limits` (8 passed). Needs census: yes, clamp markers change line paint.
- Relative-unit calculations in integer counts are not supported; no full suite, subset or census run.

## Sources

Original work.
