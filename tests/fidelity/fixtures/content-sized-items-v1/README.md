# content-sized-items-v1

The boxes that pinned Chromium gives 1,966 trees whose sizes come from content:
grid and flex items with `min-content`, `max-content` and `fit-content` as
width or limit, items that wrap in a column, items that hold a box whose width
follows from their height through a ratio, canvases with percentages in
automatic rows, and canvases with keywords and limits in blocks. Inline blocks
stand for words, because fonts differ between systems. The native test
`crates/divui/tests/grid_layout_oracle.rs` lays out the same trees.

`div-gaps.json` names the cases in which Div still differs, with the reason.
The test fails when this list is out of date in either direction.

## Provenance

- Chromium: the pinned Linux Chrome-for-Testing 147.0.7727.50 (binary sha256
  `0ba87684df0afc11faaea40ac57bd2f1d68b67191443b38215a36b90e6f08848`), device
  scale 1, a 640x480 viewport.
- Script: `tools/qualification/capture_content_sized_items_oracle.py` (sha256
  `734ee915903e1384d03ee64d2c17ce2ecd6b6dc4697777ae915b5d9395c2c7e4`), which
  holds the cases and uses `capture_grid_ratio_oracle.py`.
- Runs: twice on 25 December 2026, in a network namespace with only the
  loopback interface. The two results were the same bytes (sha256
  `49c497dae8cec4912c7c0395445d269fb6778ce641278983f9ba419d2bc67f7d`).

The cases are original. To record them again:

```bash
python3 tools/qualification/capture_content_sized_items_oracle.py --chrome <pinned chrome>
```
