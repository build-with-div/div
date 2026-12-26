# everyday-css-paint-v1

What pinned Chromium draws for everyday CSS effects: 161 small trees of
elements without text (gradients, background layers, borders, outlines,
shadows, transforms, 3D scenes, filters, blending, clips, masks, `zoom`,
images from `url()`, sizes, colours).

- `cases.json`: the input, `[style, children]` for each element.
- `chromium-linux/<name>.png`: the page's top left 160x120 pixels.
- `chromium-linux.json`: the frames' sha256 and that of the input.
- `div-gaps.json`: the frames that differ in Div, each with its number of
  pixels and its largest channel difference, by reason. The test fails when
  the list is out of date in either direction. `windows` holds the numbers
  that are others on Windows, `cpu` those of one class of CPU (the classes are
  in `canvas-traces-v1`).

`crates/divui/tests/everyday_css_paint.rs` compares the frames.

## Provenance

- Chromium: the pinned Linux Chrome-for-Testing 147.0.7727.50 (binary sha256
  `0ba87684df0afc11faaea40ac57bd2f1d68b67191443b38215a36b90e6f08848`), device
  scale 1, a 640x360 viewport.
- Run on 25 December 2026 by
  `tools/qualification/capture_everyday_css_paint_oracle.py` in a loopback-only
  network namespace. Two runs were byte-identical.
