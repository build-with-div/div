# Canvas shadows (stream canvas-shadows), 25 December 2026

The 2D context gains shadows (HTML Standard §4.12.5.1.15, "Shadows", and
§4.12.5.1.20, "Drawing model"). Owning subsystem: Canvas 2D (`div-canvas`).

## What changes

- **Attributes:** `shadowColor`, `shadowBlur`, `shadowOffsetX` and
  `shadowOffsetY`, kept in the drawing state, so `save()` and `restore()`
  cover them.
  - Each number is stored in single precision and reads back as stored, so
    0.1 reads 0.10000000149011612, and 1e40 reads the largest finite float.
  - A non-finite value is ignored, and so is a negative blur.
  - A string that is not a colour leaves `shadowColor` unchanged.
- **Drawing:** shapes, paths, strokes and text draw a shadow before their
  foreground when the shadow colour is not transparent and the blur or an
  offset is non-zero.
  - The blur is a Gaussian with a standard deviation of half of `shadowBlur`,
    as the specification defines it. It is not scaled by the transform.
  - The offset is applied in device space, after the transform.
  - Under a composite mode other than `copy`, `source-over`, `source-atop` and
    `destination-out`, the shadow is composited as its own layer before the
    foreground. `copy` draws no shadow.
- **Damage:** a drawing's dirty rectangle includes its shadow, offset and
  outset by the blur.
- **Text:** `fillText` and `strokeText` build their glyph run once, so the
  shadow and the foreground draw the same glyphs.
- **Traces:** the trace format sets and reads the four attributes.

New public items on `CanvasRenderingContext2D`: `shadow_color`,
`set_shadow_color`, `shadow_blur`, `set_shadow_blur`, `shadow_offset_x`,
`set_shadow_offset_x`, `shadow_offset_y` and `set_shadow_offset_y`.

## Verification

Nine new traces in `tests/fidelity/fixtures/canvas-traces-v1`:
`shadow-attributes`, `shadow-fill-rect`, `shadow-paths`, `shadow-transform`,
`shadow-composite` (every composite mode), `shadow-clip`, `shadow-gradient`,
`shadow-text`, and `shadow-konva`. The last one is the shadow use of the
`sample-canvas` drawing library.

- They hold 39 canvases and 62 observations. The corpus is now 61 traces, 222
  canvases and 564 observations.
- **Linux capture:** local and offline, from the pinned Chrome 147.0.7727.50.
- **Windows capture:** a GitHub Actions `windows-2025` runner (AMD class) with
  the pinned Chrome, run 51698272907.
  - The run captured every trace.
  - Before the new entries were taken, each of the 52 earlier traces' Windows
    entries and bitmaps, text included, was checked to be byte-identical to
    the stored ones.
- 38 of the 39 canvases are identical on Linux and Windows. `shadow-text`
  differs, as other text does.

| Command | Platform | Result |
| --- | --- | --- |
| `cargo test --locked -p div-canvas` | Linux (WSL), Intel | lib 11, `chromium_traces` 3, `multi_run_width` 2: all pass |
| `cargo test --locked -p div-canvas` | Windows, Intel | lib 11, `chromium_traces` 3, `multi_run_width` 2: all pass |

- Every shadow canvas and observation is exact. The two known gaps from before
  remain: `text-transform-composite.c` and `text-measure-spaces#78`.
- Needs census: no. No census page draws a canvas, and nothing outside
  `div-canvas` changes.

## Not covered

- **Shadows of images and patterns.** They use an image filter rather than a
  blurred mask. They come with `drawImage` (stream canvas-images) and with
  patterns (canvas-patterns).
- **`filter`:** not implemented.

## Sources

| Upstream file (Chromium 147.0.7727.50) | Licence | Ledger | Ported to |
| --- | --- | --- | --- |
| `modules/canvas/canvas2d/canvas_rendering_context_2d_state.h` | BSD-3-Clause | L0230 | `shadow.rs` |
| `platform/graphics/draw_looper_builder.cc` | BSD-3-Clause (own notice) | L0231 | `shadow.rs` |
| `cc/paint/draw_looper.cc` | BSD-3-Clause | L0232 | `shadow.rs` |
| `cc/paint/draw_looper.h` | BSD-3-Clause | L0233 | `shadow.rs` |
| `cc/paint/paint_flags.h` | BSD-3-Clause | L0234 | `shadow.rs` |
| `ui/gfx/geometry/rect_f.h` | BSD-3-Clause | L0235 | `shadow.rs` |
| `modules/canvas/canvas2d/canvas_rendering_context_2d_state.cc` | BSD-3-Clause | L0110 (extended) | `shadow.rs`, `context/shadow_methods.rs` |
| `modules/canvas/canvas2d/canvas_2d_recorder_context.h` | BSD-3-Clause | L0105 (extended) | `shadow.rs` |
| `ui/gfx/geometry/rect_f.cc` | BSD-3-Clause | L0179 (extended) | `shadow.rs` |
| `ui/gfx/geometry/size_f.h` | BSD-3-Clause | L0180 (extended) | `shadow.rs` |

The blur's standard deviation comes from the HTML Standard.
