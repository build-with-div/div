# Canvas images and patterns (stream canvas-images), 25 December 2026

Follows `2026-12-25-canvas-api-frames.md`. Owner: the Canvas 2D lane. Fast mode: only the tests below ran.

- **`drawImage`** (3, 5 and 9 arguments), `imageSmoothingEnabled`, `imageSmoothingQuality`, `createPattern` and `CanvasPattern.setTransform` in `div-canvas` (`CanvasImage`, `CanvasPattern`, `PatternRepetition`). A decoded image is drawn as Chromium's software raster draws a decoded `<img>`: the decode cache scales the source to a mip level, then samples it bilinearly whatever the quality. A canvas source is sampled with the quality's own filter. A non-opaque image or a pattern casts its shadow through a drop-shadow image filter, with the colour rounded to 8 bits. An image is opaque only when its file has no alpha channel.
- **divui:** `draw_image`, `draw_image_scaled`, `draw_image_sub`, `create_pattern`, `set_fill_pattern`/`set_stroke_pattern` and the smoothing attributes take a `CanvasImageSource`: an `<img>` element (`Engine::canvas_image_source` decodes its raster resource once per content hash), a `<canvas>` element, or a `CanvasImage`.
- **Traces:** 7 new traces with 4 generated images (`images/`). Captured with the pinned Linux Chrome (147.0.7727.50, sha256 0ba87684…6f08848) under `unshare --net`; two runs byte-identical; the 61 older entries unchanged.
- Named gap (div-canvas): `draw-image-shadow.s` (43 px) and `pattern-sources.psh` (248 px) differ by 1 in a channel inside the drop-shadow layer. Cause not found.
- Awaiting capture: the Windows capture of the 7 new traces (`AWAITING_CAPTURE`). It is part of the hardening phase.

| Command | Result |
| --- | --- |
| `div.py linux canvas-images test -p div-canvas --test chromium_traces --lib` (WSL) | 3 + 14 passed; 68 traces, 244 canvases, 588 observations |
| `div.py linux canvas-images test -p divui --test canvas_api` (WSL) | 15 passed |

Sources: `drawImage`, smoothing and pattern drawing are ported from Chromium 147.0.7727.50 (BSD-3-Clause): new rows L0245, L0246, L0247, L0248, L0249 and L0250; existing rows L0005, L0006, L0104, L0110, L0179, L0180, L0234 and L0235 gain the new files. Everything else is original work, following the HTML Standard's canvas image sources.
