# Unused text and ruby code removed (26 December 2026)

Owning subsystems: `crates/div-layout`, `crates/div-text`. Branch
`cleanup/unused-text-modules`, based on aeb32621. Removals only; layout and
paint output do not change.

- **Ruby.** The module `div_layout::ruby` was called only by its own tests and
  one benchmark. `<ruby>` is laid out by `layout_ruby_atomic` in
  `inline/algorithm.rs` and sized by `compute_ruby_intrinsic_inline_size` in
  `inline/items_builder.rs`.
- **First letter.** `inline/first_letter.rs` keeps `extract_first_letter` and
  its result, which `apply_first_letter_style` uses.
- **Emphasis marks.** `div_text::emphasis` keeps `should_draw_emphasis_mark`.
  The painter takes the mark's character from `TextEmphasisMark::character` in
  `div-style` and the position from the computed style.

## Verify

`cargo test -p divui --features testing --test site_pages` lays out the
`el_ruby` page example; `-p div-layout --test sp18_generated_text_tests`,
`-p div-text --lib emphasis` and `-p div-paint --test wpt_decoration_tests`
cover the code that stays.

## Not covered by a test in the engine

The removed ruby tests checked only the removed arithmetic. No test outside
the pixel comparison checks `ruby-align`, `ruby-position`, an annotation wider
than its base, ruby in vertical text or `ruby-overhang` on a real `<ruby>`.
`text-emphasis-style: filled` or `open` without a shape gives a dot in every
writing mode. The removed `default_mark_for_writing_mode`, which nothing
called, gave a sesame in vertical text. This change did not compare either
with Chrome.
