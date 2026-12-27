# Five failing oracle tests on `next`

25 December 2026.

- Sizes: a math function below zero computes to zero again (`width: calc(-10px)`); a plain negative length stays invalid, now also a relative one
  (`width: -1em`). The rule is one function for
  every `[0,∞]` length read through the shared helpers, so `padding` and others follow it too.
- A sum of a length and a percentage stays one when the percentage is zero: `height: calc(0% + 40px)` behaves as a percentage.
- Canvas: a translucent image with a colour profile decodes through its codec. The Skia binding used before passed a dangling pointer to the alpha type.
- Named gaps removed because Div agrees with Chromium: three in `custom_properties_oracle` (`calc()` in margins and padding), and
  `style-contain-literal` in `offset_metrics_oracle`.

Verify on Linux: `cargo test -p divui --features async,http,testing --test calc_sizing_oracle --test aspect_ratio_probe_oracle
--test canvas_sources --test custom_properties_oracle --test offset_metrics_oracle`, and `cargo test -p div-style -p div-canvas`.
