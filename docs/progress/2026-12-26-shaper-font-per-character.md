# The shaper chooses the face per character cluster (26 December 2026)

Owner: engine, `crates/div-text` (fidelity lane). Branch
`fidelity/shaper-font-per-character`, based on `next` 63c94cce (R3 merged).

## Fault

`TextShaper` shaped a whole run with one face, the first available font (or,
for the deterministic test profile, the first face that covers the whole run).
It then shaped again only the characters that face had no glyph for, and the
characters of a face with a `unicode-range`. A web font restricted by
`unicode-range` therefore drew every character of the run it had a glyph for,
also outside its range, when the face for those characters came from the next
family. For example, with `font-family: Latin, Fb`, where "Latin" is DejaVu
Sans for U+20-7E and "Fb" is DejaVu Serif, "café" drew its "é" in DejaVu Sans;
Chrome draws it in DejaVu Serif. CSS Fonts 4, §5.2 and §5.3 choose the face per
character, and per cluster.

## Change

After the first pass, `apply_cluster_faces` in
`crates/div-text/src/shaping/shaper.rs` asks R3's fallback list
(`Font::fallback_index_for_text`) for each extended grapheme cluster. That
call returns the first face, in the order text tries them, whose range and
glyphs cover the whole cluster. Adjacent clusters of one face are joined and
shaped again with that face. So a combining mark, a ZWJ sequence or a
variation selector stays with its base. A cluster that no face of the list
covers is left to the missing-glyph fallback, as before. The deterministic
test profile keeps its whole-run choice, because inline collection already
splits its runs per face. R3's four files are unchanged.

## Measurement

Black-box recording in the pinned Chrome 147.0.7727.50 (sha256 0ba87684...),
Linux, inside `unshare --user --map-root-user --net` with only loopback, at
scales 1 and 1.5. The page used `@font-face` rules for the repository's
DejaVuSans.ttf and DejaVuSerif.ttf, loaded as data URLs: "Latin" (Sans,
U+20-7E), "Letters" (Sans, A-Z and a-z, no space) and "Fb" (Serif, no
range). Results are the face per cluster (CDP `CSS.getPlatformFontsForNode`
on one span per cluster and on the whole run) and the widths
(`getBoundingClientRect`). Script and results are outside the repository, in
`F:\div-out\fidelity\lost-work\exp\shapeface` (`chrome_shapeface.py`,
`chrome.txt`). Windows was not recorded: new captures are Linux only. The
fonts are the same files, loaded as web fonts.

| Text | Families | Chrome faces (S Sans, F Serif) | Width at 1, 1/64 px | Width at 1.5, device 1/64 px |
| --- | --- | --- | --- | --- |
| `Abc é xyz Ω` | Latin, Fb | SSSSFSSSSSF | 7619 | 11428 |
| `café bar` | Latin, Fb | SSSFSSSS | 5227 | 7840 |
| `Hello wörld` | Letters, Fb | SSSSSFSFSSS (the space is Serif) | 7164 | 10745 |
| `Hello` | Letters, Fb | SSSSS | 3245 | 4867 |
| `Abc xyz` | Latin, Fb | SSSSSSS | 4986 | 7479 |
| `xe` U+0301 `y` | Latin, Fb | S, then e and the mark together in F, then S | 2234 | see gap |

The line height (24 px at scale 1) does not change between these cases.

## Verification

- New unit test
  `shaping::shaper::tests::each_cluster_takes_the_first_face_that_covers_it`:
  faces of every case, and widths at 20 px and 30 px, against the table. It
  fails on 63c94cce (the first case gives all faces Sans) and passes with the
  change.
- Tests, run on Linux (WSL) and Windows at the same time: div-text (lib and
  all 21 integration tests), the divui tests font_face_rule,
  text_raster_oracle, svg_label_text and native_webfont_fontations (feature
  `testing`), and the div-components test web_font_baseline. Linux: 27 test
  binaries, 1,197 passed, none failed. Windows: 27 binaries, 1,192 passed,
  none failed. svg_label_text and web_font_baseline are Linux-only and run no
  tests on Windows.
- Subset check against 63c94cce on the text-heavy ids (`*text*`,
  `*baseline*`, `*line*`, `*letter*`, `*ruby*`, `*inline*`, `*ellipsis*`,
  `*wrap*`, `css2_floats`, `css_box`, `css_display`; 6,492 comparisons in four
  profiles): no change in either direction. No census page uses a web font
  restricted by `unicode-range` in mixed text. This is a subset check, not a
  census result.

## Named gaps (alpha.2)

- Kerning across a face border. Chrome's first pass uses the first face with
  only its own characters, so in `xe` U+0301 `y` it kerns "x" with the plain
  "e" and keeps that kerning after the cluster moves to Serif (x is 11.234
  px). Div's first pass composes `é` in Sans and does not kern (x is 11.836
  px), so the run is 0.6 px wider. The same applies to ligatures that cross a
  face border.
- A cluster that no face of the list covers keeps the missing-glyph fallback.
  If the first face has a glyph for it outside its range, that face still
  draws it.
- `TextAutospace::default()` and `FontDescription::default()` still say
  Normal for text without a computed style (SVG, canvas), where Chrome's
  initial value is no-autospace (style-facts-v1). `font/description.rs` is a
  Class R file and was left alone.

## Follow-up: clusters the first face cannot draw (branch `fidelity/shaper-cluster-missing-glyphs`)

The whole Windows test of next 299a3eb0 failed one test,
`div-canvas` `multi_run_width` `multi_run_widths_match_chromium`: 21 of 728
`measureText` widths differed from Chrome in their last bits (for example
1464.841796875 against 1464.8416748046875). The cluster pass above had also
taken clusters that the first face has no glyph for. The missing-glyph
fallback handled those before, and it adds the runs' widths in Chrome's
order; the cluster pass added them in text order. Now the cluster pass skips
a cluster the first face cannot draw, and the missing-glyph fallback handles
it as before. The pass handles only the new case: a cluster the first face
can draw but another face should.

- Windows: div-text (lib and 21 integration tests), all of div-canvas, divui
  font_face_rule, text_raster_oracle and native_webfont_fontations pass,
  `multi_run_width` included. Without the fix `multi_run_width` fails; with
  the cluster pass switched off it passes.
- Linux: the same tests plus svg_label_text, web_font_baseline and
  `multi_run_width`: 28 binaries, 1,199 passed, none failed.
- `each_cluster_takes_the_first_face_that_covers_it` still passes.
- Subset check against 63c94cce on the same text-heavy ids (6,492
  comparisons): no change.
