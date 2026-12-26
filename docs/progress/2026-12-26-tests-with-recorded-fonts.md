# Tests use the fonts of their recordings (26 December 2026)

Five test files of `divui` passed on the machine that recorded Chromium and
failed on a hosted Ubuntu 24.04 runner. There were three causes.

- **Other system fonts** (`native_control_scales`, `native_popups_draw`,
  `ua_defaults_oracle`). Fontconfig answered `Arial` and `Times New Roman` with
  Liberation there. A test that compares with a recording and looks up a
  system font now has `mod recorded_fonts;`: 83 files of `divui`,
  `div-components` and `div-engine`. It points Fontconfig, before `main`, at a
  file with the eight DejaVu faces of the recordings and no other font. Without
  those faces the test ends with the packages to install. Programs and shipped
  crates do not have it.
- **Another FreeType** (`text_raster_oracle`). Skia draws system fonts with the
  machine's FreeType. With 2.13.2, 256 of the 268 rows of the page of system fonts
  differed, and no row of gray text and no row in a web font. The same 256 rows
  change with 2.14.2 when its LCD filter is off, and none when DejaVu comes from
  another build of 2.37, so it is not the font files. `rust-parity` now runs its
  tests with 2.14.2, and the test names the version when it fails with an older
  one.
- **Another maker of CPU** (`everyday_css_paint`). `blend-color` (25 pixels) and
  `blend-color-burn` (63) are one step off on AMD, from the reciprocal estimate
  that `canvas-traces-v1` already keeps by CPU class. The numbers are listed for
  the class `amd`; the rule moved to `div-canvas/tests/support/cpu_class.rs`, and
  an unknown class still fails.

Verify: `cargo test -p divui --features async,http,testing --test recorded_fonts`,
and any test above with `FONTCONFIG_FILE` set to a file with other fonts.

Named gaps:

- On a system whose FreeType is older than 2.14.2, Div's LCD text in system
  fonts can differ from Chromium's by some pixels of a row. Chromium brings its
  own FreeType.
- Chromium's frames of the two blend modes on AMD are not recorded.
- Unit tests and tests without a recording still use the machine's fonts.
