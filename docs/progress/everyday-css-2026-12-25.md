# Everyday CSS (25 December 2026)

- An app writes everyday CSS as text, in a `style` attribute, a sheet, `style!`
  or `Element::set_style`: all shorthands, calc() with every unit, all colour
  spaces, relative colours, gradients, background and mask layers, logical
  properties, filters, blending, clips, individual transforms, grid shorthands.
- `everyday-css-v1`: 1149 computed values of 230 properties and 82 blocks
  against pinned Chromium 147. `everyday-css-paint-v1`: 124 frames. What
  differs is named in each fixture's `div-gaps.json`, and a stale list fails.
- Values that need the element's font, viewport or colour scheme are kept as
  text and computed for the element (`contextual.rs`).
- Verified: `cargo test -p divui --test everyday_css_oracle --test
  everyday_css_paint --test shorthands_oracle`, `-p div-style`, `-p div-paint`.
- Clean-up: `literals_components.rs` holds too many families in one file.
