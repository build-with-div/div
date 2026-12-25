# grid-layout-v1

Pinned Chromium's rectangles for 1,216 grids of plain boxes: lines by number,
name and area, the implicit grid, automatic and dense placement, positioned
children, self and content alignment, baselines, subgrids and writing modes.
The native test `crates/divui/tests/grid_layout_oracle.rs` builds the same
boxes from the same declarations and requires the same rectangles, exactly.

`chromium-linux.json` holds under `cases`, for each name:

- `tree`: a box as a list of its declarations and then its children;
- `rects`: each box's `getBoundingClientRect()` (`x`, `y`, `width`, `height`),
  in tree order. The outer box is at the origin of the viewport.

There is no text. The one `inline-grid`, `subgrid-inline-grid`, sits on the
baseline of a line whose height depends on the font, so the test compares its
boxes relative to the grid. The test names three cases that differ: they place
items beyond line 1,000,000.

## Provenance

- Chromium: the pinned Linux Chrome-for-Testing 147.0.7727.50 (binary sha256
  `0ba87684df0afc11faaea40ac57bd2f1d68b67191443b38215a36b90e6f08848`), device
  scale 1, a 640x480 viewport.
- Script: `tools/qualification/capture_grid_layout_oracle.py` (sha256
  `da50e354f95af843b42472bacdaec6a789419ba1771f40fdb51bb2274adcbf62`), which
  holds the cases.
- Runs: twice on 25 December 2026, in a network namespace with only the
  loopback interface. The two results were the same bytes (sha256
  `29a64c3db4a6bd7e43f699a830b4f18dbcac0ff1f035b29d63c72f2e3581b89a`).

The cases are original. To record them again:

```bash
python3 tools/qualification/capture_grid_layout_oracle.py --chrome <pinned chrome>
```
