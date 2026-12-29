# Lists, counters, underlines and fonts of run-time sheets (28 December 2026)

Owning subsystems: `div-style` (`counter_names.rs`, `counter_names/styles.rs`),
`div-dom` (`generated_text.rs`, `list_ordinals.rs`), `div-layout`
(`list_marker.rs`, `inline/marker_line.rs`, `inline/pretty_wrap.rs`,
`inline/raised_text.rs`, `inline/aligned_box.rs`, `inline/line_breaker.rs`,
`intrinsic_sizing.rs`), `div-paint` (`list_marker.rs`,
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
| `boxes` | Small pages (`tools/qualification/text_details_boxes.py`): every box in them, and the bounds of the markers or lines. Items with blocks, empty markers, what is in boxes that `vertical-align` puts at the top or the bottom, `text-indent` in boxes as wide as their content, odd counter styles, lines of outer blocks, and lines that end before an inline box |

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
- A box with `vertical-align: top` or `bottom` goes to the edge of the line with
  all that is in it. Another such box in it goes to the edge of the line too, on
  its own.
- An inside marker before a block has a line of its own, with or without text
  after the block. `::first-line` styles that line. The marker stands on it as
  text would, with the item's `text-align` and `text-indent`.
- A marker without text, as with `list-style-type: ''`, has no line and lowers
  nothing. An outside marker lowers the first block in the item that has a line.
- `text-indent` counts once in the width of a box that is as wide as its
  content, and text after a block has no indent.
- An underline that comes from a block around the text's own block has the
  thickness and the place that the font of the inner block gives. An element
  with `display: contents` has no line of its own.
- An alphabetic or symbolic counter style has no text for zero, whatever its
  `range` says, and uses its fallback.
- A line ends before an inline box only when the box has no room up to the first
  place where a line can end, in the box or behind it. Before, the widest word
  of the box decided, so a line could end too early.

## Named gaps

- Floats and boxes out of the flow in an item whose inside marker is alone on
  its line: Chromium puts a float beside that line. A box out of the flow that
  has no place of its own counts the item's line without the marker.
- An outside marker does not follow a block that `position: relative` moves,
  does not count in the height of columns, does not widen the item of a flex
  container, and stands 2px lower beside a table. Inside markers beside vertical
  text stand as beside horizontal text.
- An empty inline box beside an inside marker is a little higher on the line in
  Chromium. A smaller text in decorated vertical text has a line of its own
  there.
- A word that is wider than the line and goes on behind the end of an inline box
  breaks at that end.
- The least width of a text with a negative indent leaves out its spaces. Text
  that stands right in a table row, without a cell, has no indent.
- One change in a list with `content` or another font on `::marker` lays out
  more than it has to: with 3000 items it takes about ten times as long as
  without such a rule (130 against 13 ms in a debug build).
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
  in Chromium, and one beside a float can be 1/64 narrower.
- Fonts at `http:` and `https:` URLs are not loaded.
- `initial-letter`, `text-combine-upright`, `@font-palette-values` and
  `@font-feature-values` are not built.

## Verify

    cargo test -p div-style --lib -- counter shorthand
    cargo test -p div-dom --lib
    cargo test -p div-layout --lib -- line marker intrinsic aligned
    cargo test -p divui --features async,testing --test generated_lists --test generated_lists_oracle --test text_details_oracle
    cargo test -p divui --features async,testing --test pseudo_elements --test list_markers --test font_face_rule --test text_limits
