# Canvas board example (stream canvas-board), 25 December 2026

Owner: the Canvas 2D lane. Fast mode: only the tests below ran.

- `examples/rust/canvas-board`: a drawing board on one `<canvas>`, written for this example (original work, no port). Rectangle, ellipse, line and pen tools; five colours; select and drag to move; drag the empty board or use the middle button to pan; the wheel zooms about the cursor; Undo, Redo, Clear and Reset view buttons; V, R, O, L, P, 0, Delete, Escape, Ctrl+Z, Ctrl+Y and Ctrl+Shift+Z. The model (`src/board.rs`) knows nothing of Div; a frame loop redraws the canvas when the model changed.
- Run: `cargo run -p canvas-board --features windows` (or `linux`). Without a feature it renders `canvas-board.png` headlessly. `build.rs` reserves an 8 MB main-thread stack on Windows.
- Checked in a real Windows window (debug build) with input posted to its own window and PrintWindow captures: every tool draws; select and move, pan, wheel zoom, Undo, Redo, Reset view and the R shortcut work. A freehand stroke's end shows 17–19 ms after the last mouse move (three runs), including the capture.
- Not checked in the window: Ctrl shortcuts. Posted key messages don't set the modifier state, so Ctrl+Z did nothing there. The headless test presses Ctrl+Z and passes.
- Clean-up: a canvas bitmap at 1x only (blurry on a scaled display); the window size is fixed; no hit test for an ellipse's outline only.
- Dynamic `style:` values in `view!` are typed (`Color`, `Border`), so the example parses its own `#rrggbb` strings (`hex`).

| Command | Result |
| --- | --- |
| `div.py linux canvas-board test -p canvas-board` (WSL) | 4 passed |
| `div.py cargo --windows canvas-board build -p canvas-board --features windows` | built |

Sources: original work. No ledger source.
