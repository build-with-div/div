# Skia without ICU (27 and 28 December 2026)

Owning subsystems: `crates/div-text`, the Skia build arguments. Branch
`try/skia-without-icu`, based on b935bf33c. The results under Evidence are from
Linux unless a line says otherwise; those from Windows have their own section.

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
  showcase script and the two guides. The repository's own `.cargo/config.toml`
  sets the two as well: without them the README's
  `cargo run --locked --package hello` ended in missing `hb_` symbols.
- `to_skia_features` in `font/features.rs`, which nothing called, is gone.

## Evidence

- In a build with ICU, the new script runs equal those of Skia's iterator for
  every character and for 400,000 generated texts (a temporary test, not in the
  branch; a second one, written for the review, found no difference either).
- ICU's bidi runs and Skia's script runs for 19 texts each are recorded in the
  unit tests, which had compared with ICU at run time.
- All 795 objects in `libskia.a` and all 70 in `libharfbuzz.a` are the same
  bytes with and without ICU (Linux, dev profile). Of Skia's libraries, only
  ICU, skparagraph, skshaper and the two skunicode libraries are gone.
- `cargo test -p div-text -p div-canvas` on Linux without ICU: 1211 passed,
  0 failed, 0 ignored, `multi_run_width` among them.
  Again with `next` 7780c3dc merged: 1211 passed, 0 failed, 0 ignored.
- The README's `cargo run --locked --package hello` on Linux, with no Skia
  variable in the environment, links and writes `hello.png`.
- 23 `divui` test targets about text, fonts and inline SVG on Linux: 61 passed.
- Pixels: 564 WPT pages (480 with right-to-left, bidi, vertical or orthogonal
  in their names, and all of `css_display`) at four scales. Div draws the same
  pixels with and without ICU in all 2,256 comparisons; 2,106 of them equal
  Chrome's on both sides. This is a subset check, not a census. Both sides were
  measured with page list v35, to which the recorded Chrome frames belong.
- `div-cli`, with `next` 7780c3dc merged: 72 passed on Linux and 73 on Windows,
  none ignored. On both systems the built `div` was also tried on apps with an
  older and the new Div, and with the new options, the old ones and none, in the
  file and in the environment.
- Size on Windows: ICU's data file (10,468,208 bytes) is whole in a release
  program, 35.4 % of `chart-dashboard.exe` (29,545,984 bytes, 25 December).
  skia-safe refers to it wherever it draws a text blob.
- Size on Linux: no change. `hello`, optimised and stripped, has 25,180,152
  bytes with the old Skia and 25,181,688 with the new one. The linker had left
  ICU out before as well.

## Windows, 28 December

With `next` e00fc138 merged (956b411a). Skia is the archive of the GitHub runner
(run 52128006648: clang 20.1.8, MSVC 14.44.35207), Div itself is compiled with
MSVC 14.52. Older local builds have a Skia from clang 23.1.3, so neither pictures
nor sizes can be compared with them as if only ICU had changed.

- `cargo test -p div-text -p div-canvas -p div-svg`: 1292 passed, 0 failed,
  1 ignored (it needs Linux's font fallback). Both tests of `multi_run_width`
  passed.
- `cargo test -p divui --features async,http,testing`, the library and 59 test
  files, those about text, fonts, inline SVG, selection and editing among them:
  406 passed, 0 failed, 4 ignored (three compare with Linux pictures or fonts,
  one records a cost by hand). The other `divui` test files were not run.
- A new app: `div new my-app --framework-path <checkout>` in an empty folder, then
  `div build`, both without a network. One line differs from a stranger's
  app: `FORCE_SKIA_BUILD` was taken out of its `.cargo/config.toml`, so that the
  runner's archive was used and Skia was not compiled. The program, 24,354,304
  bytes, wrote its first frame through `DIV_RENDER_PNG` with exit status 0, and the
  picture shows the template's page. Its notices list HarfBuzz and not ICU.
- ICU's data is gone: `icudt`, `icudtl` and the data's mark `CmnD` are nowhere in
  the app or in the three demos below. The same search finds `icudt` 2,241 times
  in each of these demos as packed on 26 December.
- Release programs with the feature `windows`, in bytes. The sources are two days
  apart and Skia's compilers differ, so not all of the difference is ICU; its data
  file alone is 10,468,208.

  | Demo | Package of 26 December | Without ICU |
  | --- | --- | --- |
  | chart-dashboard | 36,222,976 | 22,772,736 |
  | components-gallery | 40,335,360 | 26,962,944 |
  | markdown | 36,610,560 | 23,077,888 |

- `package_demos.py texts --offline` still stops, with 33 lines for Windows and 45
  for Linux; `next` has 36 and 48. The three missing on each system are ICU's.
  What is left are licence texts and source notices of crates, Tailwind CSS, the
  hyphenation patterns, libjpeg-turbo and libpng, all waiting for a decision.

Not run yet: a census pair, a comparison of pictures on Windows, a window on the
screen, and Linux again after this merge, which changed nothing in `div-text`,
`div-canvas` or `div-cli`.

## Other ways

- Skia's other Unicode backends (bidi, client, libgrapheme, icu4x) need a
  patched rust-skia, whose build script and `shaper.cpp` name the ICU backend.
  The first three compile a part of ICU for bidi; the sources of icu4x and
  libgrapheme are not in the checkout.
- A HarfBuzz crate would be a new dependency and a second copy, whose version
  would have to be kept equal to Chromium's.

## What a switch needs

- **Windows:** one new Skia archive, since the features and arguments are part
  of its identity. A GitHub runner built it from commit b8c4d785 (run
  52128006648) with clang 20.1.8 and MSVC 14.44.35207, and the tests of div-text
  and div-canvas passed there. Local archives come from clang 23.1.3, so pictures
  drawn with the two cannot be compared as if only ICU had changed.
  `tools/skia_prebuilt.py` now accepts an archive without `icudtl.dat` when the
  build has no skparagraph.
- **CI:** every Skia cache is built once more.
- **Apps:** an app without the new arguments no longer links (`hb_` symbols are
  missing). `div dev` and `div build` stop before the build and say what to do,
  whether the old options are in a `.cargo/config.toml`, in the environment, or
  missing altogether. They do not follow a config's `include`, and a plain
  `cargo build` has only the entry in the troubleshooting page. rust-skia's
  published archives cannot be used.
- **Apps on an older Div,** which has ICU: `div dev` builds them as before.
  `div build` has no licence text for ICU any more, so it says at once that the
  `div` of the app's own version has to package them.

## Licence records

ICU's rows in `licensing/dependencies.toml` and `licensing/package-texts.toml`
are gone, and so are its entry in the notices of `div build` and of the demo
packer, the packer's option `--skia-source`, which only ICU's text needed, and
`div build`'s list of libraries without a text. A Skia build that has ICU again
stops both tools as a library without an entry. The packer's `texts` command
for Windows reports three lines fewer, all about ICU.

Nothing else brings ICU's code or data: the three lockfiles have no ICU crate.
On Windows, `div-platform/src/time_zone.rs` asks the `icu.dll` of Windows for a
time zone's name; Div does not ship that library.

## Open

- The census pair, and pictures on Windows from two Skia builds that differ only
  in ICU, for example both from the runner.
- `tools/skia_prebuilt.py env` does not compare the id in an archive's own record
  with the folder it lies in, and on Windows the runner image never enters the
  id, because the names are looked up in the wrong case.
- The script runs leave out two refinements of UAX #24, as Skia's iterator did:
  in `abc (гд) def` the closing bracket goes to the Cyrillic run and the opening
  one to the Latin run, and Script_Extensions are not looked at.
- Not from this change: Thai, Lao, Khmer and Burmese get no line breaks between
  words, and Chinese and Japanese words are not found, because that takes a
  dictionary. Div never used ICU's.
