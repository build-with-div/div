# Lists, counters, generated content and fonts of run-time sheets (27 December 2026)

Owning subsystems: `div-style` (`counter_styles.rs`, `counter_names.rs`),
`div-dom` (`generated_text.rs`, `list_ordinals.rs`), `div-layout`
(`list_marker.rs`, `inline/pretty_wrap.rs`), `div-paint` (`list_marker.rs`),
`div-engine` (`generated_boxes.rs`, `css_images.rs`, `counter_style_sheets.rs`,
`font_face_sheet.rs`).

What was missing in CSS text and fonts, sorted by how often ordinary app style
sheets use it, and what happened to it:

1. `content` on `::marker`, and the counter `list-item`: had no effect. Built.
2. `url()` in `@font-face` of a sheet read while the app runs: always failed.
   Built.
3. Pictures in `content`: not valid. Built for `::before`, `::after` and
   `::marker`.
4. `list-style-image`: not known. Built, with `url()` and gradients.
5. `@counter-style`, and the predefined counter styles of other scripts: not
   valid. Built, all of CSS Counter Styles 3 but `speak-as`.
6. `text-wrap: balance` with a forced break did nothing. It now balances the
   lines before the first forced break, as Chromium does.
7. `text-underline-position`, `initial-letter`, `text-combine-upright`,
   `@font-palette-values`, `@font-feature-values`: left. The place of the line
   can only be recorded; the others are rare in apps.

## Evidence

`tools/qualification/capture_generated_lists_oracle.py` records, with the pinned
Chromium 147.0.7727.50 on Linux and the Ahem font:

| Group | What it holds |
| --- | --- |
| `styles` | The marker text of every predefined counter style and of rules of our own, from negative numbers to a hundred million |
| `contents` | What the accessibility tree says for `::marker` and `::before` content |
| `numbers` | The numbers of items with `start`, `reversed`, `value`, `counter-reset`, `counter-set` and `counter-increment` |
| `wraps` | The lines of balanced paragraphs with forced breaks |
| `pictures` | The size of pictures in `content` |
| `markers` | The place of marker pictures, of the item and of its text |
| `scaled` | Some of these with two device pixels to a CSS pixel |

Two runs gave the same bytes. The result is
`tests/fidelity/fixtures/generated-lists-v1/chromium-linux.json`, which
`crates/divui/tests/generated_lists_oracle.rs` compares.

## Behaviour

- `ComputedStyle::has_list_marker` decides whether an item has a marker:
  `content` of `::marker` first (`none` removes it), then the picture, then
  `list-style-type`.
- The number of a marker without `content` follows Chromium: `counter-set` of
  `list-item`, else `value`, else the previous number and the item's own
  `counter-increment` or the step of the list. `counter-reset` is ignored
  there. `counter(list-item)` is an ordinary counter that lists reset and items
  increment, and does not see `value`; that differs from CSS Lists 3, section
  4.6, and is what the recording shows.
- `CounterStyles` keeps the settled `@counter-style` rules of a document and
  writes numbers for markers, `counter()` and `counters()`. Above the ranges in
  CSS Counter Styles 3 Chromium goes on for the Chinese, Korean, Armenian and
  Hebrew styles, and so does Div.
- A `list-style-image` stands 7 device pixels from the text, at any scale. One without a size, such as a
  gradient, is a square of half the font's ascent. A picture that is missing
  leaves the bullet or number.
- A marker that is taller than the first line of the item lowers that line, also
  when the line is in a child.
- A picture in the `content` of `::before` and `::after` is a box of its own
  beside the text, in its natural size. No style rule selects it, and it is not
  in the accessibility tree. A missing one is 0 by 0.
- `Engine::set_font_file_loader` gives the bytes for a font's URL. `divui` asks
  the resource provider, then reads `data:` and `file:` URLs, and asks again
  when an app sets a provider.

## Named gaps

- Text that does not fit beside an inside marker stays on the marker's line; in
  Chromium it starts the next one.
- An inside `::marker` whose `content` is a vector picture without a size: it
  fills the line in Chromium and takes no room in Div.
- Gradients in `content`: Chromium draws one in the size of the line; Div does
  not read them.
- A vector picture without a size as `list-style-image`: its soft edge differs
  by a pixel where it is not on whole pixels.
- An item that has a `counter-reset: list-item` of its own: the counter then
  goes on for the next items in Div (CSS Lists 3, section 4.4.1), but not in
  Chromium.
- An inside number in a right-to-left list: Chromium rounds the number and its
  full stop up to sixty-fourths of a pixel apart, Div together, so the text can
  be 1/64px off.
- Screen readers: Chromium leaves the name of a marker empty when its `content`
  has a counter or a picture; Div gives the text. Chromium has a marker of two
  spaces for a `list-style-image`, Div none.
- `speak-as` in `@counter-style`, and `content: url()` on an element that is not
  a pseudo-element, have no effect.
- Fonts at `http:` and `https:` URLs are not loaded.

## Verify

    cargo test -p div-style --lib -- counter shorthand list_style content
    cargo test -p div-dom --lib
    cargo test -p divui --features async,testing --test generated_lists --test generated_lists_oracle
    cargo test -p divui --features async,testing --test pseudo_elements --test list_markers --test font_face_rule --test text_limits --test shorthands_oracle
