# CSS shorthands expand into longhands, 25 December 2026

`style!`, `stylesheet!`, `view!`'s static `style:` attributes and the `style`
attribute now take 27 shorthands through one expansion step
(`crates/div-style/src/shorthand.rs`): margin, padding, inset, gap, overflow,
flex, flex-flow, place-content, place-items, place-self, border, border-top,
border-right, border-bottom, border-left, border-width, border-style,
border-color, border-radius, outline, column-rule, background, font,
list-style, grid-area, columns and text-decoration. `grid-row` and
`grid-column` now have literals; Div stores each as one longhand.

- A CSS-wide keyword goes to every longhand. A value with `var()` pends on
  every longhand with a note of its shorthand, and is expanded after
  substitution. Longhands that are not mentioned are reset. One invalid part
  drops the declaration, or is a compile error that names the longhand and the
  text.
- Border, outline and column rule widths take any `<length>`, `thin`, `medium`
  and `thick`. They compute to whole pixels: a width between 0 and 1 is 1, any
  other is rounded down. Storage stays an integer. Shorthands reject a
  bare number (`border: 1 solid`) as Chrome does.
- The box, alignment, gap, column, `flex-*` and `font-family` longhands reject
  what Chrome rejects (`padding-top: -1px`, `margin-top: none`,
  `align-items: left`), and `list-style-type` is a name of its own.
- `style!` had no duplicate detection. Repeated declarations stay valid, and
  the later longhand wins, as in Chrome.

No ABI change. No new schema rows.

## Evidence

`tests/fidelity/fixtures/shorthands-v1/` (its README has the provenance):
Chromium's computed longhands for 1279 values and 117 blocks. Grammar: CSS Box
4, Flexbox 1, Align 3, Backgrounds 3, Borders 4, UI 4, Fonts 4, Lists 3, Grid
2, Multicol 1 and 2, Text Decoration 4, Values 4 and Cascade 4.

## Verify

On Windows; all passed:

- `cargo test -p div-macros --test shorthands_oracle`: `style!`, `stylesheet!`
  and the attribute agree on every case; error messages.
- `cargo test -p divui --features testing --test shorthands_oracle --test
  shorthand_macros`: Chromium's values, and compiled constructors against the
  run-time parse for each of the 27 shorthands.
- `cargo test --lib` of `div-style`, `div-macros`, `div-engine`, `div-ffi`,
  `divui`, `div-components` and `div-canvas`, and the style, cascade, dialog and
  user-agent sheet tests of `div-engine` and `divui`.

The whole suites, Linux and the pixel comparison were not run.

## Named gaps

`div-gaps.json` lists each case; the tests fail when one closes.

- `calc()` in these longhands (the calc() work).
- `background`: images. Without one, position, size, repeat and origin are
  checked and have no effect; there are no properties for them. Div keeps the
  last layer's attachment and clip only.
- `list-style`: `list-style-image`, and types other than `none` and `disc`.
- `font`: size keywords, `bolder`, `lighter` and system fonts. The initial
  family differs. `oblique` keeps 14 degrees where Chrome computes `italic`,
  and Chrome rounds angles to a quarter degree.
- `outline: auto`, `anchor-center`, `legacy` with a side, `hsl()`.
- `overflow: visible hidden` computes to `auto hidden` in Chrome; Div keeps
  `visible`.
- Longhand names Div lacks: `grid-row-start` and its three siblings,
  `border-top-left-radius` and its three siblings as text, `border-image`,
  `outline-offset` with a unit.
- `border-top-width: 1` and the other line width longhands still take a bare
  number, which Chrome rejects: the user-agent sheet in
  `crates/div-engine/src/dialog.rs` writes `3`, and this change does not touch
  that file. When it says `3px`, delete the fallback in `border_literal.rs`.
- `view!`'s static `style:` longhands still go through the lenient run-time
  literal parser, as before: `style:align-items="left"` compiles there and not
  in `style!`. The C API's parser takes the same extra positions.
- At device scales above 1 Chrome snaps line widths to device pixels; Div snaps
  to CSS pixels until RFC 0011.
- `view!`'s dynamic `style:name={..}` takes typed values, so names without a
  typed property (`flex`, `inset`, `background`) are static only.
