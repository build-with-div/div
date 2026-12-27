# Canvas export oracle

What pinned Chromium 147.0.7727.50 on Linux returns from `toDataURL`, `toBlob`,
`createImageBitmap`, `OffscreenCanvas` and `reset()` for small canvases whose
pixels come from formulas the Rust test repeats. JPEG and WebP files are kept
whole; a PNG keeps its type only, plus decoded pixels where `toBlob` and
`toDataURL` disagree. `inputs` records the sha256 of the Chrome binary and of
the page script.

`tools/canvas/capture_canvas_export.py` writes `chromium-linux.json`. It
evaluates the script twice and stops if the results differ. Two whole runs on
25 December 2026 wrote byte-identical files. The tests are in
`crates/divui/tests/canvas_export_bitmaps.rs`.

```bash
unshare --user --map-root-user --net bash -c "ip link set lo up; \
  python3 tools/canvas/capture_canvas_export.py --platform linux --chrome <chrome> --check"
```
