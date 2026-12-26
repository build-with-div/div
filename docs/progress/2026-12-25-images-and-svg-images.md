# Pictures off the UI thread, GIFs, and pictures and HTML in SVG (25 December 2026)

- Large pictures decode on another thread in a window (`Document::set_background_image_decoding`
  elsewhere, feature `async`). A paint decodes at most 512 by 512 pixels itself; `decoding="sync"`
  asks for all of it. Tests: `crates/divui/tests/image_decoding.rs`.
- Animated GIFs play in `img`, backgrounds and SVG `image`. Frames, delays, repeats and restarts are
  Chromium's: `animated-image-v1`, `crates/divui/tests/animated_image.rs`.
- `image` in inline SVG, and in SVG files with a `data:` URL; `foreignObject` in inline SVG: layout,
  paint, pointer, wheel, typing, selection. 52 cases at scales 1, 1.25 and 2: `svg-embedded-v1`,
  `crates/divui/tests/svg_embedded.rs`; use of HTML in SVG against the same HTML beside it:
  `crates/divui/tests/svg_html_use.rs`.
- An SVG file with no size and no `viewBox` is drawn unscaled, in an `img` too (`html-img`).

Verify: `cargo test -p divui --features async,http,testing --test animated_image --test
image_decoding --test svg_embedded --test svg_html_use`.

Gaps: the lists `GAPS`, `PIXEL_GAPS` and `OTHER_GAPS` in those tests. WebP needs another Skia build.
SVG files are read on the UI thread. HTML in the SVG files that pictures show is not painted.
