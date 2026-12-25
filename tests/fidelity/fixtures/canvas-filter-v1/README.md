# canvas-filter-v1

Canvas 2D traces of the `filter` attribute and their Chromium oracles, in the
format of `canvas-traces-v1` (see its README and
`crates/div-canvas/src/trace.rs`). `crates/div-canvas/tests/filter_traces.rs`
replays them and compares every observation with `==` and every canvas's
`getImageData` bytes byte for byte.

- `traces/*.jsonl`: written by `tools/canvas/generate_filter_traces.py`:
  the strings the attribute accepts and reads back (`filter-values`), each
  filter function on shapes (`filter-functions`) and on a canvas image
  (`filter-images`), the filter with global alpha, shadows, transforms,
  clips, `em`, save/restore and `reset()` (`filter-state`), every composite
  mode with and without a shadow (`filter-composite`), and text, patterns,
  gradients, dashed strokes and a composited image (`filter-sources`).
- `chromium-linux.json`, `chromium-linux/`: the Linux capture. There is no
  Windows capture yet; the test lists every trace in `AWAITING_CAPTURE` for
  Windows.
- `cpu-classes.json`: the RCPPS fingerprints. No canvas has a per-class
  oracle; the capture ran on the Intel class only.

## Oracle

Chromium for Testing 147.0.7727.50 (`chrome-linux64`, sha256
`0ba87684df0afc11faaea40ac57bd2f1d68b67191443b38215a36b90e6f08848`), headless
with `--disable-gpu`, run by `tools/canvas/capture_canvas_traces.py` in WSL 2
inside `unshare --user --map-root-user --net` with only loopback up, on
25 December 2026. Two complete captures into fresh directories were
byte-identical.

A draw with `drop-shadow(... currentcolor)` is not in the traces: Chromium
then marks the canvas as not origin-clean and `getImageData` throws a
`SecurityError` (seen in a separate capture of that one draw on the same
day). A missing `url()` reference is: Chromium skips it and applies the other
functions (`filter-sources`, canvases `url-missing` and `url-chain`).
