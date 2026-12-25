# Canvas board example (stream canvas-board), 25 December 2026

Owner: the Canvas 2D lane. Fast mode: only the tests below ran.

- `examples/rust/canvas-board`: a drawing board on one `<canvas>`, written for this example (original work, no port). Rectangle, ellipse, line and pen tools; five colours; select and drag to move; drag the empty board or use the middle button to pan; the wheel zooms about the cursor; Undo, Redo, Clear and Reset view buttons; V, R, O, L, P, 0, Delete, Escape, Ctrl+Z, Ctrl+Y and Ctrl+Shift+Z. The model (`src/board.rs`) knows nothing of Div; a frame loop redraws the canvas when the model changed.
- Run: `cargo run -p canvas-board --features windows` (or `linux`). Without a feature it renders `canvas-board.png` headlessly. `build.rs` reserves an 8 MB main-thread stack on Windows.
- Checked in a real Windows window (debug build) with input posted to its own window and PrintWindow captures: every tool draws; select and move, pan, wheel zoom, Undo, Redo, Reset view and the R shortcut work. A freehand stroke's end shows 17–19 ms after the last mouse move (three runs), including the capture.
- Not checked in the window: Ctrl shortcuts. Posted key messages don't set the modifier state, so Ctrl+Z did nothing there. The headless test presses Ctrl+Z and passes.
- Text tool (T): click, type, Enter or Escape ends it; drawn with `fillText`, measured with `measureText` for selection and moving. Checked in the window: "Hello Div" typed key by key.
- The board fills the window: a ResizeObserver on the canvas (device-pixel-content-box) sizes the bitmap in device pixels and the drawing is scaled by the ratio, as a web app keeps a canvas sharp. Checked in the window at 1584x961. Sharpness at 1.25x and 1.5x is checked headlessly: the bitmap's size in device pixels and a fully dark device pixel in a 2px edge.
- Undo, Redo, Clear and Reset view get the tool buttons' explicit border and background until Div has a default button look.
- PNG export: `CanvasImage::encode_png` (Skia's PNG encoder), `HtmlCanvasElement::to_png` and `to_data_url` (`data:,` for a canvas with no pixels). `to_blob(callback, type)` encodes at the call and calls back in a later task. The board's Save PNG asks with the system save dialog (`div::dialog`) and writes through `to_blob`; a build without a window feature writes to the Pictures folder.
  - Named gaps: every type encodes PNG (Chromium also encodes `image/jpeg` and `image/webp`); the PNG's bytes are not compared with Chromium's, only its decoded pixels in the test.
- Clean-up: no hit test for an ellipse's outline only; text is one line.
- Dynamic `style:` values in `view!` are typed (`Color`, `Border`), so the example parses its own `#rrggbb` strings (`hex`).

| Command | Result |
| --- | --- |
| `div.py linux canvas-board test -p canvas-board` (WSL) | 6 passed |
| `div.py linux canvas-board test -p divui --test canvas_api` and `--lib base64` (WSL) | 18 (with `testing`) and 1 passed |
| `div.py cargo --windows canvas-board build -p canvas-board --features windows` | built |

Sources: original work. No ledger source.
