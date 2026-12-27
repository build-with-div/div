# Skia without ICU, a trial on Linux (27 December 2026)

Owning subsystems: `crates/div-text`, the Skia build arguments. Branch
`try/skia-without-icu`, based on b935bf33c. Built and tested on Linux only.

- **What needed ICU.** skia-safe's feature `textlayout` turns on Skia's
  modules skparagraph, skshaper and skunicode, and with them ICU. Div used one
  thing from them: skshaper's iterator over runs of one script.
- **What replaces it.** `div-text/src/shaping/script_runs.rs` splits a text by
  the Script property (UAX #24), from `unicode-script`, which div-text already
  used. No new dependency.
- **HarfBuzz stays Skia's own copy.** Without `textlayout`, rust-skia leaves
  HarfBuzz out. `skia_pdf_subset_harfbuzz=true skia_use_system_harfbuzz=false`
  in `SKIA_GN_ARGS` brings it back through Skia's PDF module. These arguments
  are now in the eight workflow blocks, the flags `div new` writes, fuzz, the
  showcase script and the two guides.
- `to_skia_features` in `font/features.rs`, which nothing called, is gone.

## Evidence

- In a build with ICU, the new script runs equal those of Skia's iterator for
  every character and for 400,000 generated texts (a temporary test).
- ICU's bidi runs and Skia's script runs for 19 texts each are recorded in the
  unit tests, which had compared with ICU at run time.
- All 795 objects in `libskia.a` and all 70 in `libharfbuzz.a` are the same
  bytes with and without ICU (Linux, dev profile). Of Skia's libraries, only
  ICU, skparagraph, skshaper and the two skunicode libraries are gone.
- `cargo test -p div-text -p div-canvas` on Linux without ICU: 1211 passed,
  0 failed, 0 ignored, `multi_run_width` among them.
- Size: ICU's data file (10,468,208 bytes) is whole in a Windows release
  program, 35.4 % of `chart-dashboard.exe` (29,545,984 bytes, 25 December), and
  in div-text's Linux test program with ICU. The Linux test program without ICU
  has neither the data nor an ICU function. No app was measured without ICU.

Not run yet: the pixel comparison of `css_text` and `css_writing_modes`, the
`divui` tests, the `div-cli` tests, and anything on Windows.

## Other ways

- Skia's other Unicode backends (bidi, client, libgrapheme, icu4x) need a
  patched rust-skia, whose build script and `shaper.cpp` name the ICU backend.
  The first three compile a part of ICU for bidi; the sources of icu4x and
  libgrapheme are not in the checkout.
- A HarfBuzz crate would be a new dependency and a second copy, whose version
  would have to be kept equal to Chromium's.

## What a switch needs

- **Windows:** one new Skia archive, since the features and arguments are part
  of its identity. Not built and not tested. `tools/skia_prebuilt.py` now
  accepts an archive without `icudtl.dat` when the build has no skparagraph.
- **CI:** every Skia cache is built once more.
- **Apps:** an app without the new arguments in `.cargo/config.toml` no longer
  links (`hb_` symbols are missing). `div dev` warns about an older file but
  does not rewrite it. rust-skia's published archives cannot be used.
- **Licences:** the ICU entries in `licensing/dependencies.toml`,
  `licensing/package-texts.toml` and `crates/div-cli/src/notices.rs` can go once
  no platform ships ICU. They are unchanged here.
