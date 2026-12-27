# Canvas API: frames, settings, shadows and relative fonts (stream canvas-api), 25 December 2026

Follows `2026-12-25-canvas-api.md`. Owning subsystem: Canvas 2D (`div-canvas`). Only the tests below ran.

- **Every frame:** `HtmlCanvasElement` is a `view!` child. `draw_every_frame(settings, f)` runs `f(context, time)` in each animation frame until `FrameLoop::stop`, or until the canvas or the document is gone. A window redraws when a canvas was drawn on since its last commit.
- **Opaque canvas:** an undrawn `alpha: false` canvas paints black, as Chrome does. The new `div_paint::opaque_black_canvas_frame` makes the frame. `opaque-undrawn` in `canvas_element_pixels` now matches byte for byte at 1x and 2x. Named gap (paint): at 1.25x and 1.5x, and with `opaque-undrawn-t`'s half-pixel transform, Chrome keeps the black to whole device pixels inside the background's anti-aliased edge. Div draws it as a bitmap, so the edge pixels differ.
- **`getContextAttributes()`:** the engine stores the first call's settings (`Engine::canvas_context_2d_with_settings`, `canvas_context_settings`, `CanvasContextSettings`), and the context returns them.
- **Shadows:** `shadowColor`, `shadowBlur`, `shadowOffsetX` and `shadowOffsetY` are forwarded.
- **Relative `font` sizes:** `em` and `%` resolve against the canvas element's computed font size, and `rem` against the root element's, as the HTML Standard says. A canvas that is not connected resolves against 10px. `div-canvas` gains `set_font_size_base`.
  - Named gap: not compared with Chrome yet; this needs a capture of connected and detached canvases. `larger` and `smaller` still resolve as before.

| Command (Windows) | Result |
| --- | --- |
| `cargo test --locked -p divui --features testing --test canvas_api` | 14 passed |
| `cargo test --locked -p div-engine --test canvas_element_pixels` | 1 passed |
| `cargo test --locked -p div-engine --test canvas_element` | 12 passed |
| `cargo test --locked -p div-canvas --lib relative` | 1 passed |
| `cargo test --locked -p div-paint --lib canvas_frame` | 3 passed |

Sources: original work, following the HTML Standard (canvas `getContextAttributes`, the `font` attribute's relative sizes). No ledger source.
