# What the board and chart samples needed, 25 December 2026

- A press on a `<canvas>` or an image starts no text selection and keeps the one there is. Before, drawing on a canvas with the mouse selected the page's nearest text, and a second click at one place selected a word. An inline `<svg>` stays like any other block: a press takes the nearest text.
- Evidence: 40 scenarios added to `text-selection-v1` (`canvas-*`, `atomic-*`, `svg-*`, `image-*`), captured twice from Chrome for Testing 147.0.7727.50 on Linux with equal results. The 127 older scenarios came out as they were.
- Verify: `cargo test -p divui --test text_selection_oracle`.
- Gaps, named in the test: Chromium can put the end of a selection before or after a canvas or an image; Div takes the nearest text (`canvas-drag-from-text`, `image-beside`, `image-drag-from-text`). Embedded documents and media were not captured and behave as before. `Element::set_style` does not show in `Element::attributes` as a `style` attribute; the DOM's does.
- Needs census: no (pointer input only).

## Sources

Original work. The captures above.
