# Text as in Chrome

- **What:** five causes of text that differed from pinned Chromium 147. Hinting above scale 1 (system fonts: none; web fonts: as at 1x, and no ascent shift); a phase rule for 10px text; SVG text's strike size, start and width; web fonts under a CSS scale, now fitted at their device size; advances under medium and full hinting.
- **Markdown page:** `RasterConfiguration::default()` is Chromium's grayscale text, not its LCD text. The example now asks for `RasterConfiguration::chromium()`, and its sheet names the font of `pre` and the alignment of cells, which only a browser's own sheet gave. Its page without the picture and the tasks: 48,894 differing pixels before, 56 after (Windows, 1x, one measurement, not a committed test).
- **Evidence:** `tests/fidelity/fixtures/text-raster-v1` (33 pictures on Linux, 7 on Windows, line metrics on Windows), captured by `tools/qualification/capture_text_raster_oracle.py`.
- **Verify:** `--test text_raster_oracle`, `svg_label_text` (all 28 rows exact), `native_webfont_fontations`, `svg_embedded`, div-svg `text_corpus`, div-canvas `chromium_traces`, on Linux and Windows.
- **Gaps, listed in the tests:** text turned by an angle (Linux, small levels); a transformed box that starts on half a device pixel draws one pixel higher than in Chromium; Inter's kerned pairs under full hinting; aliased text; one pixel at half opacity.
- **Gaps outside them:** Arial and Times New Roman on Windows differ in single glyphs, and Div's own result changed between runs; cause unknown.
- **Open for the owner:** Linux windows keep the grayscale default. RFC 0012 leaves that to an RFC of its own. `div_platform::fontconfig_raster_configuration()` reads the desktop's settings for an app that asks.
- **Needs census:** yes.
