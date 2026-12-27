# grid-intrinsic-v1

Pinned Chromium's rectangles for 1,320 grids whose width follows from their
content, or that are narrower than it: flexible, intrinsic and limited columns
with items in one and several of them, in grids of `min-content`,
`max-content`, `fit-content` and definite width. The native test
`crates/divui/tests/grid_layout_oracle.rs` builds the same boxes from the same
declarations and requires the same rectangles, exactly.

`chromium-linux.json` has the format of `grid-layout-v1`. There is no text: an
item's content is two floats of 60px and 80px.

## Provenance

- Chromium: the pinned Linux Chrome-for-Testing 147.0.7727.50 (binary sha256
  `0ba87684df0afc11faaea40ac57bd2f1d68b67191443b38215a36b90e6f08848`), device
  scale 1, a 640x480 viewport.
- Script: `tools/qualification/capture_grid_intrinsic_oracle.py` (sha256
  `22e3a0f48d5e6d434c3acd6097273f91f2dd733eb24d049e12f534b6f1c2bd5f`), which
  holds the cases and uses `capture_grid_layout_oracle.py`.
- Runs: twice on 25 December 2026, in a network namespace with only the
  loopback interface. The two results were the same bytes (sha256
  `690a956a134664dbe89a0a06a1f706db026e03d6166e4fb66e8542131529c778`).

The cases are original. To record them again:

```bash
python3 tools/qualification/capture_grid_intrinsic_oracle.py --chrome <pinned chrome>
```
