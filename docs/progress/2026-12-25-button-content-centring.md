# Button content in the block direction (25 December 2026)

- **What changed (div-layout, `block.rs`):** a button's content is centred in its content box, margins included, whatever
  its `appearance` or `align-content`; content that doesn't fit starts at the content edge. Before, only native buttons
  were centred, and in the border box. Vertical writing modes are covered. A `display: block` button is now a formatting
  context root. Static positions of out-of-flow boxes that a farther ancestor contains move with the content, for
  `align-content` on ordinary blocks too. Flex and grid buttons keep their own layout.
- **Evidence:** HTML Standard, Rendering, "Button layout"; 80 cases captured from pinned Chrome 147 (Linux, headless, no
  network) by `tools/qualification/capture_button_layout_oracle.py` into `tests/fidelity/fixtures/button-layout-v1/`.
- **Verify:** `cargo test -p divui --features async,testing --test button_layout_oracle` (every rectangle exact, native
  appearance on and off; 144 mismatches with the old layout code) and `cargo test -p div-components --lib radio_group`.
- **Named gaps:** `<input type=button|submit|reset>` has no content box in Div and its `value` isn't painted, so there is
  nothing to centre (div-engine, div-paint). The style parser has no `aspect-ratio` literal; the test sets the typed value
  (div-style). `::scroll-button()` boxes keep their earlier path; no case covers them. No case has text.
