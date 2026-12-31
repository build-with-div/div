# Apple Silicon text and fractional edge checks

The [macOS workflow on main](https://github.com/build-with-div/div/actions/runs/52980399121)
at `74f9f146` ran on a virtual Apple M1 with macOS 15.8.3 and Xcode 16.4.
Of 581 test programs, the Rust harnesses reported 12,495 passed, four
failed and 38 ignored. The example, default app, documentation tests
and resident memory checks passed. The system font collection was left
intact.

## Where the four assertions failed

- **Text geometry.** In `crates/divui/tests/support/mac_text.rs`, the
  `wrap-b-cjk` override selected both spans by tag. The leading Latin
  span has one rectangle, exactly the recorded [100, 40, 130, 50].
  Only the b element and its nested CJK span use the two CoreText
  rectangles. `text_details_oracle.rs` now passes the node index. All
  four nodes still have exact checks.
- **SVG text.** In `crates/divui/tests/inline_svg_text.rs`, the red em
  covers part of the pixel at (15, 24) just as the blue em does at
  (45, 11). Both the 29 and 31 December M1 runs recorded [255, 208, 208]
  on the red edge. Pin that sample on macOS and also require white
  one pixel above it. Keep the original edge on other hosts.
- **Font fallback.** The test in
  `crates/div-text/src/shaping/long_text_tests.rs` assumes no font has
  U+F0000. In the [first retry](https://github.com/build-with-div/div/actions/runs/52991613033)
  all five candidate characters had a face. For this single unit test,
  `font/collection.rs` and `font/installed_faces.rs` now permit lookup
  by family name, including Apple Color Emoji, but disable fallback to
  unlisted installed faces. The test checks the original U+F0000 between
  the original neighbors, requires the full character count and checks
  the precise missing character. Both the flag and its branch are test
  only. The adjacent installed-font tests retain normal fallback.
- **Fractional coverage.** At scale 1.5 the last tile ends at device
  coordinate 232.5 in `crates/div-paint/src/painter.rs`. On M1 the
  recorded BGRA edge is [242, 216, 203, 255] and the corner is
  [252, 245, 242, 255]. The first retry recorded both edges, the corner
  and the inside and outside pixels together. A second drawing bypasses
  CSS and the gradient entirely. It uses a plain 30 by 30 solid square
  within a 35 by 35 Skia picture, because the gradient has reached its
  outer stop at all five sample points. Div must match that drawing and
  the five exact platform samples. Other targets keep the previous
  values. The M1 difference from the Linux reference remains visible
  and is not a measurement against a Mac browser.

## Checks

At `9fbd9cba` the first M1 retry passed 12,497 tests, failed two and
ignored 38. Both divui cases passed. The font lookup and edge failures
motivated the closed fixture and the separate control at `81592854`.
The [next Mac run](https://github.com/build-with-div/div/actions/runs/53005339391)
uses the same full workflow and check settings.

Both revisions passed all four focused tests on Linux ARM64, with the
locked checkout Skia archive and ordinary system fonts. The later
run also exercised the independent solid picture comparison.

```sh
cargo test --offline --locked -p div-paint -p div-text -p divui \
  --features divui/desktop --lib --test inline_svg_text \
  --test text_details_oracle --no-fail-fast -- \
  spaced_pattern_keeps_its_fractional_border_box_edge \
  an_unknown_character_is_the_only_missing_one \
  svg_text_positions_and_paints_styled_spans_and_text_on_a_path \
  boxes_stand_where_chromium_puts_them
```

These changes exercise tests and test helpers only. No production
raster path, fixture bytes, support count or census result changes.
