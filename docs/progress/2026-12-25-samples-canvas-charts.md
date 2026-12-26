# What the board and chart samples needed, 25 December 2026

- A press on a `<canvas>` or an image starts no text selection and keeps the one there is. Before, drawing on a canvas with the mouse selected the page's nearest text, and a second click at one place selected a word. An inline `<svg>` stays like any other block: a press takes the nearest text.
- Evidence: 40 scenarios added to `text-selection-v1` (`canvas-*`, `atomic-*`, `svg-*`, `image-*`), captured twice from Chrome for Testing 147.0.7727.50 on Linux with equal results. The 127 older scenarios came out as they were.
- SVG text in a font with an optical-size axis keeps `opsz` at its CSS font size when the drawing or the display is scaled. Before, labels in Inter were too narrow above 1x.
- New oracle `svg-label-text-v1`: seven kinds of chart label at eight fractions of a pixel, at 1x, 1.25x, 1.5x and 2x, captured from the same Chrome; a recapture is equal. With the `opsz` change 63,475 pixels differ at 1.25x, 1.5x and 2x together, 123,223 before; at 1x it is 4,554 either way.
- Verify: `cargo test -p divui --test text_selection_oracle` and, on Linux, `cargo test -p divui --features testing --test svg_label_text`.
- **Gap (owner: SVG text):** no label row is exact yet. The letters' places and widths are Chromium's, their antialiasing is not: a few levels at 1x, and above 1x Chromium fits letters to device rows where Div does not. The counts are in the test. On the charts sample, with a system font, this is the only difference from Chromium. Two causes were tried and ruled out: the raster policy of document text, and the font's own device scale.
- Gaps, named in the test: Chromium can put the end of a selection before or after a canvas or an image; Div takes the nearest text (`canvas-drag-from-text`, `image-beside`, `image-drag-from-text`). Embedded documents and media were not captured and behave as before. `Element::set_style` does not show in `Element::attributes` as a `style` attribute; the DOM's does.
- Needs census: yes, SVG pages with text in a font that has an `opsz` axis; the selection change is pointer input only.

## Sources

Original work. The captures above.
