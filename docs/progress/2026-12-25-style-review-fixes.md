# Style review fixes, 25 December 2026

- Border, `outline-width` and `column-rule-width` lengths keep their fraction until the root zoom, so they are rounded once, in device pixels. The typed `Border` value rounds as CSS text does.
- `clip-path: url(#id)` and `mask: url(#id)` work on HTML boxes and the outer `svg`; clips also apply to hit tests. References and the typed fields replace each other.
- `&` nested in a `::backdrop` rule matches no element. `view!` follows `is_empty()`, `len()`, `is_some()` and `is_none()`.

Evidence: `tests/fidelity/fixtures/style-fixes-v1`, two equal captures of Chrome 147: line widths at five scales, 19 pages at scales 1 and 2, 18 of them exact.
Verify: `divui` tests `style_fixes_oracle`, `backdrop_stylesheet`, `view_attributes`.

Named gaps:

- `clip-containing-block`: Chrome clips an absolutely positioned descendant whose containing block is outside the clipped box; Div does not.
- With `border-style: solid` and no declared width, Chrome's captured border is 3 device pixels at every scale; Div zooms it.
- Clips that need a mask to paint are not looked at in hit tests. Percentages inside a clip or mask on a box have no capture.
- `view!` does not follow a user's `Display` that reads a signal. A value used in `class:x={items.is_empty()}` now moves into the effect.

## Sources

Original work. CSS Masking 1, CSS Nesting 1, CSS Values 4 and captures of Chromium 147.0.7727.50.
