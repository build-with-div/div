# Fixes from the review of the document tree

25 December 2026.

- A text control in a closed `details` stays hidden at every display scale. It appeared above scale 1.
- `::backdrop`: `em`, `rem`, background sizes, positions and gradient stops scale once with the display scale.
- `rem` in view-timeline insets and animation range offsets is the document element's font size, as in the cascade.
- `attr()` in generated content keeps the letter case of attribute names outside HTML.
- The engine's hidden `set_renderer_style` compares the old and new transform in the same unit.

Evidence: HTML, "The details and summary elements"; CSS Values 4, "Font relative lengths"; CSS Values 5, "attr()"; RFC 0011
(a page at scale `k` equals the page authored `k` times as large). There is no new Chrome capture.

Verify: `cargo test -p div-engine --test root_zoom --test animation_attachment_ranges` and `cargo test -p div-dom --lib`.
Each new test fails when its fix is taken out.

Named gap: image layers of the `background` shorthand have no text form, so the backdrop test uses typed layers.
