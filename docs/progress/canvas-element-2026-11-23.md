# Canvas element, engine half (C1 step 5a), 23 November 2026

RFC 0008 §2 and Amendment 1: a `<canvas>` is a replaced element with a bitmap
size, a 2D context and a frame that paint draws as Chromium 147.0.7727.50 does.
The public `divui` types and the element gate in RFC 0008 §7 item 5 are owed by
5b. This step does not claim that gate.

**Results below are Linux only.** The Windows run has not happened yet.

## What changes

- **`div-dom`:** `ReplacedResourceKind::Canvas(CanvasSlotId)` and a table of
  opaque frames, so the crate still has no Skia dependency.
- **`div-engine`:** the canvas table, HTML's `width` and `height` rules, reset,
  the 2D context and the frame commit.
- **`div-canvas`:** `alpha: false` as a truly opaque surface, Blink's lazy
  backing store, `ResetAlphaIfNeeded`, and a snapshot that is `None` before the
  backing store exists.
- **`div-paint`:** the canvas draw as viz's `SoftwareRenderer::DrawTextureQuad`
  does it, including the background that Chromium's canvas layer carries.

## Sources

Each file's licence header was checked alone before its body was read. No file
was quarantined. `layout_replaced.h`, `computed_style.h` and `layout_object.h`
were not read, so replaced sizing and `HasBoxDecorations` come from Div's code,
the specification and the oracle.

| Chromium file | Licence | Ported to |
| --- | --- | --- |
| `core/html/canvas/html_canvas_element.{h,cc}` | Apple BSD | `div-engine`, `div-paint`, `div-canvas` |
| `core/html/canvas/canvas_rendering_context_host.cc` | Chromium BSD | `div-engine` |
| `core/layout/layout_html_canvas.cc` | Apple BSD | `div-paint` |
| `core/paint/html_canvas_painter.cc` | Chromium BSD | `div-paint` |
| `components/viz/service/display/software_renderer.cc` | Chromium BSD | `div-paint` |
| `modules/canvas/canvas2d/canvas_rendering_context_2d.cc` | Apple BSD | `div-canvas` |
| `modules/canvas/canvas2d/canvas_2d_recorder_context.{h,cc}` | Chromium BSD | `div-canvas` |
| `platform/graphics/canvas_resource_provider.cc` | Chromium BSD | `div-canvas` |

`div-canvas`'s notices are in its `THIRD_PARTY.md`. The notices for
`div-engine` and `div-paint` wait for the owner's decision on their form.

## Verification

The oracle is `tests/fidelity/fixtures/canvas-element-v1`: 29 pages at device
scales 1, 1.25, 1.5 and 2, with real zoom above scale 1, captured on Linux and
Windows by `tools/canvas/capture_canvas_element.py`.

```bash
cargo test -p div-canvas -p div-paint -p div-engine --lib \
  --test canvas_element --test canvas_element_pixels --test chromium_traces
```

- 25 of the 29 pages are byte-exact at scales 1 and 2.
- 9 of the 29 pages are byte-exact at all four scales.
- A gap that starts matching fails `canvas_element_pixels`, so its entry has to
  be removed.

## Known gaps

| Gap | Pages and scales | Owner | Source |
| --- | --- | --- | --- |
| No `image-rendering` property | `render-pixelated`, all scales | engine (style) | `InterpolationQualityForCanvas` in `html_canvas_painter.cc` |
| An undrawn `alpha: false` canvas paints nothing where Blink fills black | `opaque-undrawn`, `opaque-undrawn-t`, all scales | Canvas 2D lane, waits for a decision on one more public item | `HTMLCanvasElement::PaintInternal` |
| A transformed `<img>`'s background edge (Div 159, Chromium 219 at scale 1) | `bg-img-t`, scales 1 and 2 | engine; no canvas is involved | The `bg-img-t` oracle page |
| Box backgrounds and transforms at fractional scales; a plain `<div>` is wrong too | 17 pages at 1.25 and 1.5 | engine, RFC 0011 | `FRACTIONAL_BACKGROUND` and `FRACTIONAL_TRANSFORM` in `canvas_element_pixels.rs` |
| LCD text on an `alpha: false` canvas is **unmeasured**. Blink allows it, and Div keeps grayscale | No oracle page | Canvas 2D lane | `canvas_resource_provider.cc`; the comment in `raster_surface` |
| Broken-image icon on a lost context | Not in the oracle | Canvas 2D lane, 5b | `HTMLCanvasElement::PaintInternal` |
| IDL `width` property and `getContext` kind rules | Not in the oracle | Canvas 2D lane, 5b | `html_canvas_element.idl` |

## Not run yet

- The Windows pixel run.
- The census pair for fixtures that contain `<canvas>`.
- The damage tests, which need the partial-redraw work (A1) on `main`.
