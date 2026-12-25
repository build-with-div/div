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
  substitution, once for all longhands of the element. `view!` cannot apply
  either yet and says so (see the gaps). Longhands that are not mentioned are
  reset. One invalid part drops the declaration, or is a compile error that
  names the longhand and the text.
- Border, outline and column rule widths take every length unit Div knows,
  `thin`, `medium` and `thick`. They compute to whole pixels: a width between 0
  and 1 is 1, any other is rounded down, and none is wider than 33554431, about
  where Chrome stops too. Storage stays an integer. Shorthands reject a bare
  number (`border: 1 solid`) as Chrome does.
- The box, alignment, gap, column, `flex-*` and `font-family` longhands reject
  what Chrome rejects (`padding-top: -1px`, `margin-top: none`,
  `align-items: left`), and `list-style-type` is a name of its own.
- Lengths now also take `in`, `cm`, `mm`, `q`, `pt` and `pc`, except in
  `transform` and the grid track lists, whose literals read lengths on their
  own. `rgb()` takes a percentage alpha.
- Layout: a grid item whose end line comes before its start line spans the
  area between them (`crates/div-layout/src/grid.rs`; CSS Grid 2, 8.3.1).
  Before, the end line was ignored.
- Paint: a huge outline no longer overflows an addition.
- `style!` had no duplicate detection. Repeated declarations stay valid, and
  the later longhand wins, as in Chrome.

No ABI change. No new schema rows.

## Evidence

`tests/fidelity/fixtures/shorthands-v1/` (its README has the provenance):
Chromium's computed longhands for 1302 values and 117 blocks. Grammar: CSS Box
4, Flexbox 1, Align 3, Backgrounds 3, Borders 4, UI 4, Fonts 4, Lists 3, Grid
2, Multicol 1 and 2, Text Decoration 4, Values 4 and Cascade 4.

## Verify

All passed. After these runs nothing changed but formatting and this record.

On Windows:

- `cargo test -p div-macros --lib --test shorthands_oracle`: `style!`,
  `stylesheet!` and the attribute agree on every case; `view!`'s static
  attributes read values as `style!` does; error messages.
- `cargo test -p divui --features testing --test shorthands_oracle --test
  shorthand_macros`: Chromium's values, compiled constructors against the
  run-time parse for each of the 27 shorthands, and painting huge widths.
- `cargo test --lib` of `div-style`, `div-macros`, `div-layout`, `div-paint`,
  `div-engine`, `div-canvas`, `div-svg`, `div-ffi`, `div-components` and
  `divui`.
- `div-layout`: `grid_reversed_lines_tests` (new), the three other `grid_*`
  tests, `sp12_new_fc_tests`, `sp20_static_visual_tests`. `div-paint`:
  `sp11_round22_border_tests`, `sp13r_multicol_paint_tests`,
  `text_paint_tests`. `div-engine`: `style_attribute`, `rule_cascade`,
  `dialog_oracle`, `fragmented_grid_positioned_ownership`.
- `divui`: `calc_style_literals`, `cascade_oracle`, `css_dropped_names`,
  `custom_properties_cascade`, `custom_properties_oracle`, `dialog_element`,
  `dialog_oracle`, `dialog_wpt`, `native_primitive_styles`, `style_macro`,
  `style_preset`, `stylesheet_macro`, `typed_style_constructors`,
  `ua_form_controls_oracle`, `ua_text_sections_oracle`.

The whole suites on both platforms, the other integration tests, a release
build's timing and the pixel comparison were not run.

## Named gaps

`div-gaps.json` lists each captured case that differs, and the test fails when
one closes. The last five entries below have no captured case and no test
guards them.

- `calc()` in these longhands (the calc() work).
- Relative units: `dvh`, `svh`, `lvh` and the like, `vi`, `vb`, `cap`, `ic`,
  `rlh` and the other root font units, and container units (`cqw`).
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
- `border-top-width: 1` and the other line width longhands still take a bare
  number, which Chrome rejects. Two users depend on it: the user-agent sheet in
  `crates/div-engine/src/dialog.rs` writes `3`, and `set_border` in
  `crates/div-components/src/css.rs` is called with `"1"` by seven components.
  The fallback in `border_literal.rs` can go once both write `px`.
- Longhand names Div lacks: `grid-row-start` and its three siblings,
  `border-top-left-radius` and its three siblings as text, `border-image`,
  `outline-offset` with a unit.
- `view!`: a CSS-wide keyword or `var()` in a static `style:` attribute is a
  compile error that says so, for shorthands and longhands, because
  `Element::set_property` cannot take them before RFC 0014 step 5. The dynamic
  `style:name={..}` takes typed values, so names without a typed property
  (`flex`, `inset`, `background`) are static only.
- The C API's `divui_style_value_parse` and `div-components` call
  `parse_literal`, which this change does not route through the expansion step.
  It still has the older compound grammars for `border`, `gap`, `font` and
  others, and they disagree with the new ones: `1px solid` is no `border`, and
  `gap` takes `auto`. It also takes extra alignment positions
  (`align-items: left`). Clean-up: remove those arms from `property.rs`.
- At device scales above 1 Chrome snaps line widths to device pixels; Div snaps
  to CSS pixels until RFC 0011.
- Comments in `crates/div-components/src/{css,tabs}.rs` still say that Div has
  no `flex` shorthand and that a border width is a bare integer.
