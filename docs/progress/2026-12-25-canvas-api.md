# Canvas API, PR 1 (stream canvas-api, RFC 0008 step 5b), 25 December 2026

Applications can draw. `divui` gains `HtmlCanvasElement` and
`CanvasRenderingContext2d` with the names that RFC 0008 §3 fixes, and a drawn
canvas shows in the next frame without an explicit commit. Owning
subsystem: Canvas 2D (`div-canvas`).

## What changes

- **`divui::canvas` (new):**
  - `HtmlCanvasElement`: `create`, `from_element`, `element`, `width`,
    `height`, `set_width`, `set_height` and `get_context_2d`.
    - `width` and `height` reflect their attributes as HTML's `unsigned long`
      with a default: a value past 2147483647 sets the default, 300 or 150.
    - Setting either one, even to its current value, clears the bitmap and
      resets the context.
  - `CanvasRenderingContext2dSettings` (`alpha`, `will_read_frequently`,
    `color_space`, `desynchronized`) and `PredefinedColorSpace` (`Srgb`).
  - `CanvasRenderingContext2d`: every member that `div-canvas` has, in snake
    case. It also re-exports the canvas value types: `ImageData`,
    `TextMetrics`, `CanvasGradient`, `Path2D` and the rest.
    - Members whose IDL throws return `Result<_, DomException>`. The others
      return their value directly, as RFC 0008 §3 requires.
    - A handle borrows the engine for one call at a time, so a draw inside an
      event handler or animation frame callback is safe.
    - Calls on a lost context, one too large to allocate, do nothing and read
      initial values. `is_context_lost` reports it, and setting a size that
      fits restores the context.
- **`divui::DomException` (new):** the web error type, named as script sees
  it.
- **`div-engine`:**
  - `Engine::scene` first commits every canvas whose bitmap changed since its
    last commit. Drawing before a frame, including in a
    `request_animation_frame` callback, therefore shows in that frame.
    `commit_canvas_frame` stays for embedders that need it earlier.
  - New public `Engine::canvas_bitmap_size`.
  - `canvas_context_2d` now clones the font collection only when it creates
    a context.
- **`divui` depends on `div-canvas`:** `Cargo.toml` and the three lockfiles
  gain the edge, with no version changes.

## Verification

| Command | Platform | Result |
| --- | --- | --- |
| `cargo test --locked -p divui --test canvas_api` | Windows | 9 passed |
| `cargo test --locked -p div-engine --test canvas_element` | Windows | 12 passed |
| `cargo test --locked -p div-engine --test canvas_element_pixels` | Windows | 1 passed |

`canvas_api` covers:
- the size attributes and their reflection;
- `from_element`, and every `get_context_2d` call reaching one context;
- the reset when a size is set;
- the errors that throw;
- a lost context and its recovery;
- a detached canvas;
- a drawn canvas showing in the next rendered frame without a commit, and
  drawing in an animation frame callback showing in that frame.

Needs census: no. No census page draws a canvas. The commit in
`Engine::scene` does nothing for a document without a drawn canvas.

## Left for the stream's next pull requests

- `font` sizes relative to the canvas element's computed font (`em`, `rem`,
  `%`, `larger`, `smaller`). They resolve against 10px today and need a
  capture of connected and detached canvases.
- The broken-canvas icon for a lost context.
- `opaque-undrawn`: an undrawn `alpha: false` canvas. Chrome fills it black;
  Div paints nothing. This needs one more public item, which is not
  decided yet.
- `getContextAttributes()`: the settings are accepted but not stored.
- The shadow members, once the shadow pull request is on `main`.
- PR 2: the element gate (RFC 0008 §7 item 5), with the `canvas-host` files
  through this API.

## Sources

Original work. It follows the HTML Standard's canvas element (`width`,
`height`, `getContext`) and its reflection of `unsigned long`, and RFC 0008
§3's names. It adds no ledger source.
