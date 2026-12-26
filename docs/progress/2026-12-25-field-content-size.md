# 25 December 2026 — Content-sized text controls

- Content-sized text inputs and textareas measure the editor text (or placeholder), not the authored `value` or `rows`/`cols`. A textarea's auto block size uses wrapping at its used inline size and respects min/max size.
- The Textarea component requests content sizing; its gallery section shows a multiline example.
- Evidence: CSS Basic UI 4 `field-sizing` and `text-limits-v1` (Chrome 147.0.7727.50). The public test also measures growth and shrinkage after editing the value.
- Windows: `cargo test -p divui --features testing --test text_limits` (4 passed); `cargo check -p div-components -p components-gallery` passed. No successful Linux run, full suite or census. Needs census: yes, native control geometry.
- Still to qualify: number widgets, intrinsic keywords, vertical editor painting, and aspect-ratio interactions.

## Sources

Original work.
