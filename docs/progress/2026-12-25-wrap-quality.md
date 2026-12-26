# 25 December 2026 — Wrap quality

- `balance` chooses legal breaks to reduce raggedness across a short paragraph without changing the greedy line count. `pretty` tries to avoid a short, single-word ending by rebreaking only the tail. Both reuse the ordinary shaped line breaker and cap the search.
- Evidence: CSS Text 4 `text-wrap-style` and text-limits-v1 (Chrome 147.0.7727.50); exact line starts for eight public-API paragraphs with default, balance and pretty modes.
- Windows: `cargo test -p divui --features testing --test text_limits` (7 passed). An additional Ahem diagnostic found shared line-breaking differences in captured paragraphs 12 and 19; not a passing oracle claim.
- No full suite or census. Needs census: yes. Floats, first-line styling, clamped text and complex paragraph segmentation do not use the new search. Proportional-font coverage and breaker search cost need qualification.

## Sources

Original work.
