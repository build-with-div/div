# Lists, counters, generated content and fonts of run-time sheets (26 December 2026)

Owning subsystems: `div-style` (`counter_styles.rs`, `counter_names.rs`),
`div-dom` (`generated_text.rs`, `list_ordinals.rs`), `div-engine`
(`generated_boxes.rs`, `counter_style_sheets.rs`, `font_face_sheet.rs`).

What was missing in CSS text and fonts, sorted by how often ordinary app style
sheets use it, and what happened to it:

1. `content` on `::marker`, and the counter `list-item`: had no effect. Built.
2. `url()` in `@font-face` of a sheet read while the app runs: always failed.
   Built.
3. Pictures in `content`: not valid. Built for `::before` and `::after`.
4. `@counter-style`, and the predefined counter styles of other scripts: not
   valid. Built, all of CSS Counter Styles 3 but `speak-as`.
5. `text-wrap: balance` with a forced break: left. Which lines Chromium
   balances can only be recorded.
6. `list-style-image`, `text-underline-position`: left. The distance of the
   picture and of the line can only be recorded.
7. `initial-letter`, `text-combine-upright`, `@font-palette-values`,
   `@font-feature-values`: left, rare in apps.

## Behaviour

- `ComputedStyle::has_list_marker` decides whether an item has a marker:
  `content` of `::marker` first (`none` removes it), then `list-style-type`.
- Lists reset `list-item` and items increment it, with `start`, `reversed` and
  `value`, unless the style names the counter itself (CSS Lists 3, section 4.6).
- `CounterStyles` keeps the settled `@counter-style` rules of a document and
  writes numbers for markers, `counter()` and `counters()`. `decimal-leading-zero`
  now writes -5 as `-5`, not `-05`: section 3.6 counts the sign in the width.
- A picture in `content` is a box of its own beside the text, in its natural
  size. No style rule selects it, and it is not in the accessibility tree.
- `Engine::set_font_file_loader` gives the bytes for a font's URL. `divui` asks
  the resource provider, then reads `data:` and `file:` URLs, and asks again
  when an app sets a provider.

## Named gaps

- Chromium's results are not recorded yet for these cases.
  `tools/qualification/capture_generated_lists_oracle.py` records marker texts,
  counters, balanced lines and picture sizes. Until it has run, the tests rest
  on the specifications. Open with it: the fallback of `cjk-earthly-branch` and
  `cjk-heavenly-stem` past their last sign, texts of more than 120 characters
  (written in the fallback style here), and the size of a missing picture (0 here).
- `counter-reset` or `counter-increment` of `list-item` changes what
  `counter(list-item)` writes, not the number of a marker without `content`.
- Pictures in the `content` of `::marker`, gradients in `content`, and
  `content: url()` on an element that is not a pseudo-element have no effect.
- Fonts at `http:` and `https:` URLs are not loaded.

## Verify

    cargo test -p div-style --lib -- counter_
    cargo test -p div-dom --lib
    cargo test -p divui --test generated_lists
    cargo test -p divui --test pseudo_elements --test list_markers --test font_face_rule
