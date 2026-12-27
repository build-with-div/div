# 25 December 2026 — Textarea defaults

- A textarea starts with the concatenation of its direct text children, not its `value` attribute. The live editor value is separate from the DOM attribute; dirty values survive child changes until reset.
- The Textarea component now supplies child text. The form-data oracle no longer needs its textarea adapter.
- Evidence: HTML Living Standard, the `textarea` element; `text-limits-v1/chromium-linux.json` (Chrome 147.0.7727.50), textarea mutation sequence.
- Windows: `cargo check -p div-components`; `cargo test -p divui --features testing --test text_limits --test form_data_oracle` (3 passed). Linux suite and census not run. Needs census: yes, textarea contents can change pixels.

## Sources

Original work.
