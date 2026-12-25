# Text and SVG review findings, 25 December 2026

- **Point size:** HarfBuzz gets the specified size in CSS pixels on a scaled display too. A font with size-dependent
  tracking (`trak`) had the tracking of twice its size at 200%. Test: `div-text/tests/display_scale_tests.rs`.
- **Fallback fonts:** a fallback face is looked up by the exact text. "A" and "a" shared one entry, so with a family
  split into subset files one of them got a face without its glyph.
- **Shape cache:** all texts that fall back to one face share its font object. 300 labels in a fallback face are now
  cached between passes; before, each label was shaped again every time.
- **Custom typefaces (Linux):** system faces and web fonts use one store, `shaping/glyph_typefaces.rs`. A glyph set keeps
  its typeface when other text adds glyphs, so unchanged web-font text keeps its fingerprint. Each of the two caches
  keeps at most 32 MiB, estimated, plus the newest typeface.
- **`switch`:** the finding was already fixed in the paint review (`2026-12-25-area-paint-review.md`).

Verify: `cargo test -p div-text`. Open: a web font's cache entry still copies the whole font file for each size.
