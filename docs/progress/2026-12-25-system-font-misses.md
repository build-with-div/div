# 25 December 2026 — Cache absent system font families

- The chart dashboard repeats unsuccessful installed-family searches from layout and paint. The existing instance cache only holds successful resolutions. Linux made 4,770 backend searches per animated frame for absent Segoe UI, Inter and Noto Sans; Windows made about 3,180 for Inter and Noto Sans, costing only about 5 ms per frame there.
- A document-owned, bounded negative cache skips repeated empty system style sets, independent of font size and weight. Application faces still win; registry changes and explicit cache clears discard misses. A new collection starts empty.
- Four-frame debug profile on `b4722f61`: Linux mount 18.95 → 2.38 s, later advance-and-draw 13.02–15.23 → 0.16–0.32 s. Windows mount 2.33 → 2.43 s, later frames 0.11–0.32 → 0.12–0.25 s (no clear wall-clock gain). Both did zero backend family searches after mount with the cache.
- A separate cached/uncached run compared all four bitmaps byte for byte on each platform and found no different pixels. This is not a full animation or browser census. The Windows frame-2 digest varied across separate profile runs.
- Reproduce the short headless profile with `test -p chart-dashboard system_font_frame_times -- --ignored --nocapture`. The diagnostic run also timed shaping and raster separately and counted backend family and character-fallback calls.
- Unit tests cover repeated misses, bounded eviction, explicit clearing, collection ownership, and registering a formerly missing family. Before merging `next`, Windows passed 820 `div-text` font/fallback and unit tests (one existing ignore); Linux passed `style_fixes_oracle`, `text_control_oracle`, and `text_selection_oracle` (10 tests).

## Sources

Original work.
