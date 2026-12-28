# Lists, counters, underlines and fonts of run-time sheets (28 December 2026)

Owning subsystems: `div-style` (`counter_names.rs`, `counter_names/styles.rs`),
`div-dom` (`generated_text.rs`, `list_ordinals.rs`), `div-layout`
(`list_marker.rs`, `inline/marker_line.rs`, `inline/pretty_wrap.rs`,
`inline/raised_text.rs`, `intrinsic_sizing.rs`), `div-paint` (`list_marker.rs`,
`applied_decorations.rs`, `decoration_baseline.rs`, `underline_place.rs`),
`div-engine` (`generated_boxes.rs`, `counter_style_sheets.rs`,
`font_face_sheet.rs`).

What was missing in CSS text and fonts, sorted by how often ordinary app style
sheets use it, and what happened to it:

1. `content` on `::marker`, and the counter `list-item`: had no effect. Built.
2. `url()` in `@font-face` of a sheet read while the app runs: always failed.
   Built.
3. `text-underline-position`: had no effect. `under`, `left` and `right` are
   built. An underline also runs straight under raised and lowered text, such
   as a footnote's number in a link; it followed that text before.
4. Text beside an inside marker without room for it stayed on the marker's
   line, and a box as wide as its content left out the marker and
   `text-indent`. Both follow Chromium now.
5. `@counter-style`, and the predefined counter styles of other scripts: not
   valid. Built for `list-style-type`, all of CSS Counter Styles 3 but
   `speak-as`.
6. `text-wrap: balance` with a forced break did nothing. It now balances the
   lines before the first forced break, as Chromium does.
7. Pictures in `content` and `list-style-image`: not built, see the gaps.

## Evidence

Two scripts record pinned Chromium 147.0.7727.50 on Linux with bundled fonts,
each twice with equal results.

`tools/qualification/capture_generated_lists_oracle.py`, in
`tests/fidelity/fixtures/generated-lists-v1`:

| Group | What it holds |
| --- | --- |
| `styles` | The marker text of every predefined counter style and of rules of our own, from negative numbers to a hundred million |
| `contents` | What the accessibility tree says for `::marker` and `::before` content |
| `numbers` | The numbers of items with `start`, `reversed`, `value`, `counter-reset`, `counter-set` and `counter-increment` |
| `wraps` | The lines of balanced paragraphs with forced breaks |
| `markers`, `scaled` | Where markers, items and their text stand, at one and two device pixels to a CSS pixel |
| `pictures` | The size of pictures in `content`, for the work that is left |

`tools/qualification/capture_text_details_oracle.py`, in
`tests/fidelity/fixtures/text-details-v1`:

| Group | What it holds |
| --- | --- |
| `inside` | Items with an inside marker in narrow boxes and in boxes as wide as their content: the item, each line of its text, the marker |
| `underlines`, `scaled` | The rows and columns of the underline for each `text-underline-position`, with thicknesses, offsets, styles and vertical text |
| `raised`, `raised_scaled` | Each kind of line in a box with a child that `vertical-align` moves or that has another font size |
| `vertical` | Underlines of vertical text on both sides, with thicknesses and offsets |
| `elements` | `content: url()` on elements, for the work that is left |

## What the recordings settle

- `content` of `::marker` comes before `list-style-type`, and `none` removes the
  marker.
- The number of a marker without `content` follows Chromium: `counter-set` of
  `list-item`, else `value`, else the previous number and the item's own
  `counter-increment` or the step of the list. `counter-reset` is ignored
  there. `counter(list-item)` is an ordinary counter that lists reset and items
  increment, and does not see `value`; that differs from CSS Lists 3, section
  4.6, and is what the recording shows.
- Above the ranges in CSS Counter Styles 3 Chromium goes on for the Chinese,
  Korean, Armenian and Hebrew styles, and so does Div.
- A marker that is taller than the first line of the item lowers that line, also
  when the line is in a child.
- An underline with `under` stands a device pixel outside the em box of the
  decorating element's font, plus `text-underline-offset`, on the row that this
  is in. The em box is that of the typographic ascender and descender, not of
  the font's ascent and descent.
- An underline follows the baseline of the box that has it. An overline and a
  line through the text follow the top of each text; the line through the text
  is as far under it as in the box that has the line.
- In vertical text an underline stands a pixel outside the em square: on the
  left, or with `right` on the right, and an overline then changes sides.
- `vertical-align: top` and `bottom` align the box of the element's line height
  and not its border box. What is in that box makes the box taller, and the line
  only where the box does not fit in it. `text-top` and `text-bottom` align to
  the rounded ascent and descent of the parent's font.
- An inside marker before a block has a line of its own, with or without text
  after the block. `::first-line` styles that line.

## Named gaps

- `list-style-image`, `url()` and gradients in `content`, the names of
  `@counter-style` rules and of other predefined styles in `counter()` and
  `counters()`, and `text-underline-position` with `from-font` or with two
  keywords. They need a new property row, a new field and new variants of the
  style types.
- An item that has a `counter-reset: list-item` of its own: the counter then
  goes on for the next items in Div (CSS Lists 3, section 4.4.1), but not in
  Chromium.
- Screen readers: Chromium leaves the name of a marker empty when its `content`
  has a counter; Div gives the text.
- `speak-as` in `@counter-style` has no effect.
- An underline in a box with a child that `vertical-align: top` or `bottom`
  moves follows that child's text.
- Wavy underlines stand one or two pixels too high, and beside vertical text
  they do not follow `text-underline-position`.
- Letters that `text-orientation: upright` sets upright take their horizontal
  advance; Chromium takes the vertical one, so the text is longer there. An
  underline does not skip the ink of upright letters.
- The line through a link's own text next to a raised child: a pixel lower in
  Chromium.
- On Linux a word whose space hangs at a line's end is 1/64 of a pixel wider than
  in Chromium.
- Fonts at `http:` and `https:` URLs are not loaded.
- `initial-letter`, `text-combine-upright`, `@font-palette-values` and
  `@font-feature-values` are not built.

## Verify

    cargo test -p div-style --lib -- counter shorthand
    cargo test -p div-dom --lib
    cargo test -p divui --features async,testing --test generated_lists --test generated_lists_oracle --test text_details_oracle
    cargo test -p divui --features async,testing --test pseudo_elements --test list_markers --test font_face_rule --test text_limits
