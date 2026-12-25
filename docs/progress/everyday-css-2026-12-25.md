# Everyday CSS (25 December 2026)

- An app writes everyday CSS as text, in a `style` attribute, a sheet, `style!`
  or `Element::set_style`: all shorthands, calc() with every unit, all colour
  spaces, relative colours, gradients, background and mask layers, logical
  properties, filters, blending, clips, individual transforms, grid shorthands.
- `everyday-css-v1`: 1149 computed values of 230 properties and 82 blocks
  against pinned Chromium 147. `everyday-css-paint-v1`: 156 frames.
  `everyday-css-boxes-v1`: rectangles, sizes and hits of 30 trees. What
  differs is named in each fixture's `div-gaps.json`, and a stale list fails.
- Values that need the element's font, viewport or colour scheme are kept as
  text and computed for the element (`contextual.rs`).
- Rules style `::before`, `::after` (boxes of their own in block, flex, grid
  and absolute layout) and `::placeholder`; `content` has counters, quotes and
  `attr()`. `url()` names an image that the document's resource provider loads.
- 3D scenes: `perspective`, `transform-style`, `backface-visibility` and the
  order by depth, in paint, in rectangles and for the pointer. Planes that
  cross are ordered by their centres, not cut apart, and a child behind its
  parent's plane still covers the parent's background.
- `zoom`, `field-sizing`, mask longhands with `mask-composite`,
  `background-blend-mode`, `-webkit-text-stroke`, `clip-path: path()`.
- Verified: `cargo test -p divui --test everyday_css_oracle --test
  everyday_css_paint --test everyday_css_boxes --test pseudo_elements --test
  shorthands_oracle`, `-p div-style`, `-p div-paint`.
- Clean-up: `literals_components.rs` holds too many families in one file.
- Left: SVG images from `url()` (the SVG work), `content: url()`,
  `::selection`, `image-set()`, `mask-mode`, longer hues, `position-area`.
