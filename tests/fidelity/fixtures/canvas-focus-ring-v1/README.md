# canvas-focus-ring-v1

What pinned Chrome 147 draws for `drawFocusIfNeeded`, captured by
`tools/canvas/capture_focus_ring.py` on 25 December 2026:

- Windows: the pinned `chrome-win64` build, locally on Windows 11.
- Linux: the pinned `chrome-linux64` build (sha256 `0ba87684...6f08848`), in
  WSL inside `unshare --user --map-root-user --net` with only loopback up.

Each platform was captured twice with identical results, and the two
platforms are identical. 21 cases, each a 60x40 canvas holding a button as
fallback content: `chromium-<platform>.json` has each case's focused element,
whether `:focus-visible` matched, the sha256 of its `getImageData` bytes and
its count of painted pixels; `chromium-<platform>/<case>.png` the bytes.

What the captures show: the ring is drawn only for a focused element inside
the canvas (not the canvas itself), whether or not `:focus-visible` matches.
It is a 5-unit stroke of the path in #101010, with butt ends and corners
rounded to radius 5, under the transform and the clip; the stroke style,
line settings, alpha, shadow, compositing, dashes and filter do not apply,
`color-scheme: dark` on the canvas changes nothing, and the path is kept.
`crates/divui/tests/canvas_fallback.rs` builds every case in Div and requires
the same bytes and focus.
