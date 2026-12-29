# 25 December 2026 — Cache absent system font families

- The chart dashboard repeats unsuccessful installed-family searches from layout and paint. The existing instance cache only holds successful resolutions. Linux made 4,770 backend searches per animated frame for absent Segoe UI, Inter and Noto Sans; Windows made about 3,180 for Inter and Noto Sans, costing only about 5 ms per frame there.
- A document-owned, bounded negative cache skips repeated empty system style sets, independent of font size and weight. Application faces still win; registry changes and explicit cache clears discard misses. A new collection starts empty.
- Four-frame debug profile on `b4722f61`: Linux mount 18.95 → 2.38 s, later advance-and-draw 13.02–15.23 → 0.16–0.32 s. Windows mount 2.33 → 2.43 s, later frames 0.11–0.32 → 0.12–0.25 s (no clear wall-clock gain). Both did zero backend family searches after mount with the cache.
- A separate cached/uncached run compared all four bitmaps byte for byte on each platform and found no different pixels. This is not a full animation or browser census. The Windows frame-2 digest varied across separate profile runs.
- Reproduce the short headless profile with `cargo test -p chart-dashboard system_font_frame_times -- --ignored --nocapture`. (Since 29 December the dashboard brings its own fonts and the test is called `frame_times`.) The diagnostic run also timed shaping and raster separately and counted backend family and character-fallback calls.
- Unit tests cover repeated misses, bounded eviction, explicit clearing, collection ownership, and registering a formerly missing family. Before merging `next`, Windows passed 820 `div-text` font/fallback and unit tests (one existing ignore); Linux passed `style_fixes_oracle`, `text_control_oracle`, and `text_selection_oracle` (10 tests).

- After merging `next` at `99bf5dde`, Linux passed 822 `div-text` tests, the same three oracle targets, and `font_face_rule` plus `native_font_source_metadata` (7 more tests). The chart fresh-drawing test passed in 73.01 s on Linux and 50.29 s on Windows (debug). Windows `cargo check -p div-text -p chart-dashboard` passed.
- Subset check versus `99bf5dde`: `--test wpt/css_sizing/*min-content* --scale 1` gave 21 exact, no differences or errors on either revision. No full census was run.

## Sources

Original work.
