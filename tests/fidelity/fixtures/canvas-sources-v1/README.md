# Canvas sources oracle

What pinned Chromium 147.0.7727.50 on Linux does with the sources of a 2D
canvas: `drawImage` and `createPattern` with images that have a colour profile,
SVG images, patterns scaled to nothing, `<img>` elements without a usable
picture, relative font sizes, and the type of a `toBlob` result.

`tools/canvas/capture_canvas_sources.py` generates the images and writes
`chromium-linux.json`, which holds both. It captures twice and stops if the two
results differ. The tests are in `crates/divui/tests/canvas_sources.rs`.

```bash
unshare --user --map-root-user --net bash -c "ip link set lo up; \
  python3 tools/canvas/capture_canvas_sources.py --chrome <chrome> --check"
```
