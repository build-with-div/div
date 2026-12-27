# grid-ratio-v1

Pinned Chromium's rectangles for 2,788 grids whose items have an aspect ratio:
boxes with a preferred ratio (with and without content, padding, borders and
`box-sizing: border-box`), canvases with a natural one, and items that hold
such canvases, in rows and columns of fixed and automatic size, with every
kind of preferred, minimum and maximum size and alignment. More cases cover
perpendicular items, auto-repeated tracks of grids with a ratio, and which
tracks are sized a second time. The native test
`crates/divui/tests/grid_layout_oracle.rs` builds the same boxes from the same
declarations and requires the same rectangles, exactly.

`chromium-linux.json` has the format of `grid-layout-v1`. A style that starts
with `canvas 20x10;` belongs to a canvas of that natural size. There is no
text.

## Provenance

- Chromium: the pinned Linux Chrome-for-Testing 147.0.7727.50 (binary sha256
  `0ba87684df0afc11faaea40ac57bd2f1d68b67191443b38215a36b90e6f08848`), device
  scale 1, a 640x480 viewport.
- Script: `tools/qualification/capture_grid_ratio_oracle.py` (sha256
  `d8bb832a9d1351a950921b55ed373144b83051ffa5aa67fd2d36157e6f08534c`), which
  holds the cases and uses `capture_grid_layout_oracle.py`.
- Runs: twice on 25 December 2026, in a network namespace with only the
  loopback interface. The two results were the same bytes (sha256
  `60d5cecabf46ef862545b2ee9e390f759606cb62ac8678847276a801b27f9885`).

The cases are original. To record them again:

```bash
python3 tools/qualification/capture_grid_ratio_oracle.py --chrome <pinned chrome>
```
