# Unused first-line module removed (26 December 2026)

Owning subsystem: `crates/div-layout`. Branch `cleanup/unused-first-line`,
based on 3be9e947. A removal only; layout and paint output do not change.

The module `div_layout::inline::first_line` was called only by its own tests,
`sp13_h_advanced_tests` and `sp13_i_wpt_tests`. `::first-line` is styled by
other code:

- `div-engine`: `Engine::set_pseudo_style` and
  `Engine::resolve_authored_pseudo_styles` compute the pseudo-element's style
  and store it in the element's `first_line_style`.
- `div-layout`: `inline_layout_from_items_with_layout` in
  `inline/algorithm.rs` breaks the first line with its own items, which
  `InlineItemsData::apply_first_line_style` in `inline/items_builder.rs`
  restyles. `FirstLineContext` in `constraint_space.rs` carries the style of a
  block to the first line inside its descendants.

`docs/renderer/generated/author-style-inventory.json` is generated again. It
also drops the entries for the ruby and first-letter code removed earlier.
`background_current_color` leaves the list: in the three crates it covers, only
this module read the field. `div-style` still uses it.

## Verify

`cargo test -p div-layout --test sp18_generated_text_tests` lays out a
`::first-line` with a larger font. It fails when `apply_first_line_style`
ignores the pseudo-element's style. `-p div-engine --lib -- pseudo` and
`-p div-engine --test authored_property_removal` check the computed style.

## Not covered by a test in the engine

Outside the pixel comparison, no test checks on a laid-out first line that
`::first-line` sets `color`, `background-color`, `font-family`, `font-style`,
`font-weight`, `letter-spacing`, `word-spacing` or `text-decoration-line`, or
that a `currentcolor` background follows a color set on the pseudo-element.
The removed tests checked these only on the removed functions.
