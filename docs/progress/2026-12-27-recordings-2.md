# Recordings for colour names, transform origins, default features and colour functions (27 December 2026)

- `named-colors-v1`: 980 names in CSS, in a canvas and in `<font color>`: the 148 names of CSS Color 4, its keywords and
  system colours, `lightslateblue` and `violetred`, and 786 names the script makes of a CSS name and a number. CSS and a
  canvas refuse all 786. `lightslateblue` and `violetred` are refused in CSS and accepted in a canvas and in HTML's colour
  attributes.
- `transform-origin-v1`: 696 boxes. The origin, and its sum with the reference box's offset, are single precision, as
  the comment in `div-layout`'s `transform.rs` says. Matrices and the angles of skews and rotations are double.
- `default-features-v1`: Chrome started without flags, and with the feature off. The range name `scroll` is there by
  default, which corrects a comment in `animation.rs`; so is the separate drawing of a path of one arc.
- `color-values-v1`: 2037 colours. The percentages of `oklab()` and `oklch()` are also in CSS Color 4 section 9.4.
- Fixed by them: CSS no longer accepts the two extra names; a canvas accepts system colours; `matrix()`, `matrix3d()`,
  `skew()` and rotations keep double precision; `hwb()` clamps negative parts, and relative `hsl()` doesn't; in
  `color-mix()`, which colours have no hue, and which missing components are carried over; an `rgb()`, `hsl()` or
  `hwb()` colour inside another colour isn't rounded to bytes, and `none` after `from` is 0; the curves of `a98-rgb` and
  `prophoto-rgb` and the primaries of the first; the numbers of a computed colour from a million on and below a millionth.

Named gaps, each in its test: nine system colours have other values on Windows, where Chrome follows the Windows
settings (Div has the Linux ones everywhere); the last digits of 214 colours on Windows and 213 on Linux, most of them
mixes, with the number of each kind pinned; the hue of a grey converted from another space, which is what the rounding
leaves and can be any (two colours); no `animation-range` property in CSS (the ranges are in the Rust interface).
Not in a test: Chrome limits a translation to about 33554428px, Div doesn't.

Verify: `cargo test -p divui --test named_colors_oracle --test transform_origin_oracle --test color_values_oracle
--test default_features_oracle`, on Windows and on Linux. The captures are the four
`tools/qualification/capture_*_oracle.py` of these names, with `--platform` and `--chrome`.
