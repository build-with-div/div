# Canvas element oracle

What pinned Chromium 147.0.7727.50 does with a `<canvas>` element, on Windows
and Linux. `tools/canvas/capture_canvas_element.py` writes everything here
except `pages.txt` and this file.

- `pages.txt`: 29 pages covering background edges, the canvas's own content
  edge, `alpha: false`, `object-fit`, `object-position`, `image-rendering` and
  intrinsic size.
- `chromium-<platform>/<page>-<scale>.png`: each page at device scales 1, 1.25,
  1.5 and 2, with real zoom above scale 1 (RFC 0010). That is 116 frames per
  platform.
- `chromium-<platform>.json`: each frame's SHA-256, and a `state` key with the
  default size, `width` and `height` parsing, what resets a bitmap, cloning and
  repeated `getContext` calls.

The two platforms' frames decode to identical pixels, and their state results
are equal. Each capture was repeated with `--check` and matched. On Windows, the
first `--check` stopped when Chromium failed one capture (`fit-cover` at scale
2). The cause was not traced, and the rerun matched all 116 frames.

```powershell
python tools/canvas/capture_canvas_element.py --platform windows --chrome <chrome.exe> --check
```

```bash
python3 tools/canvas/capture_canvas_element.py --platform linux --chrome <chrome> --check
```
