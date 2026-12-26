# Tests use the fonts of their recordings (26 December 2026)

Five test files of `divui` passed on the machine that recorded Chromium and
failed on a hosted Ubuntu 24.04 runner. Two causes are known, the third is not
proven yet.

- **Other system fonts** (`native_control_scales`, `native_popups_draw`,
  `ua_defaults_oracle`). Fontconfig answered `Arial` and `Times New Roman` with
  Liberation there. A test that compares with a recording and looks up a
  system font now has `mod recorded_fonts;`: 84 files of `divui`,
  `div-components` and `div-engine`. It points Fontconfig, before `main`, at a
  file with the eight DejaVu faces of the recordings and no other font. Without
  those faces the test ends with the packages to install. Programs and shipped
  crates do not have it.
- **Another FreeType, not proven** (`text_raster_oracle`). 256 of the 268 rows of
  the page of system fonts differed there: all LCD text, none of the gray rows and
  no further row in a web font. It is not the font files, since every row is as
  listed with another build of DejaVu 2.37. Skia draws LCD text in a system
  font with the machine's FreeType, 2.13.2 there and 2.14.2 here, so the library
  is the likely cause. Whether that is its version, how it was built or something
  else is not known. `rust-parity` now gives its tests the library of Ubuntu
  26.04, with which every row is as listed here; no hosted runner has run them
  with it yet. When the test fails with a version other than 2.14.2, it names it.
- **Another maker of CPU** (`everyday_css_paint`). `blend-color` (25 pixels) and
  `blend-color-burn` (63) are one step off on that runner. That is the size and
  the kind of the difference in the CPU's reciprocal estimate, which
  `canvas-traces-v1` already keeps by CPU class. The numbers are listed for the
  class `amd`; the rule moved to `div-canvas/tests/support/cpu_class.rs`, and an
  unknown class still fails.

Verify: `cargo test -p divui --features async,http,testing --test recorded_fonts`,
and any test above with `FONTCONFIG_FILE` set to a file with other fonts.

Named gaps:

- On the hosted runner with its own FreeType 2.13.2, Div's LCD text in system
  fonts differs from Chromium's by some pixels of a row. Chromium brings its own
  FreeType; which other builds of the library differ is not measured.
- The numbers for `amd` come from one run on Linux, which did not print the class
  of its CPU. They also apply to Windows, where nobody has measured them; other
  numbers there would fail the test. Chromium's frames of the two blend modes
  on AMD are not recorded.
- Unit tests and tests without a recording still use the machine's fonts.
