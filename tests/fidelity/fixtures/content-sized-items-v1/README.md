# content-sized-items-v1

The boxes that pinned Chromium gives 2,753 trees whose sizes come from content:
grid and flex items with `min-content`, `max-content` and `fit-content` as
width or limit, items that wrap in a column, items that hold a box whose width
follows from their height through a ratio, canvases with percentages in
automatic rows, canvases with keywords and limits in blocks, boxes with a
percentage height in containers of automatic height, absolutely positioned
boxes with percentage padding or vertical lines, and flex containers as wide as
items with limits, margins and padding. Inline blocks stand for words, because
fonts differ between systems. The native test
`crates/divui/tests/grid_layout_oracle.rs` lays out the same trees.

`div-gaps.json` names the cases in which Div still differs, with the reason.
The test fails when this list is out of date in either direction.

## Provenance

- Chromium: the pinned Linux Chrome-for-Testing 147.0.7727.50 (binary sha256
  `0ba87684df0afc11faaea40ac57bd2f1d68b67191443b38215a36b90e6f08848`), device
  scale 1, a 640x480 viewport.
- Script: `tools/qualification/capture_content_sized_items_oracle.py` (sha256
  `7fff7d69ff0afa03ed5ab9cd5320fb521e59d10e1f22c2d5a1e5800ed6cd761c`), which
  holds the cases and uses `capture_grid_ratio_oracle.py`.
- Runs: twice on 25 December 2026, in a network namespace with only the
  loopback interface. The two results were the same bytes (sha256
  `689e125fdb99a436286b76d03e49ae4e79c55fb43f8bb0bca2e711f8beeb8da4`).

The cases are original. To record them again:

```bash
python3 tools/qualification/capture_content_sized_items_oracle.py --chrome <pinned chrome>
```
