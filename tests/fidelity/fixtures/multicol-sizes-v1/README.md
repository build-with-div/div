# multicol-sizes-v1

The boxes that pinned Chromium gives 1,044 trees: multi-column containers as
wide as their smallest and largest content (`size-`), a box beside a
multi-column grid item, aligned to its first or last baseline (`baseline-`),
and block-level boxes with vertical lines in a horizontal block (`vertical-`).
Inline blocks stand for words, because fonts differ between systems. The native
test `crates/divui/tests/grid_layout_oracle.rs` lays out the same trees. In the
first two groups it compares the second box only, the container's inline size
and the place of the box beside it, not how the columns fill.

`div-gaps.json` names the cases in which Div still differs, with the reason.
The test fails when this list is out of date in either direction.

## Provenance

- Chromium: the pinned Linux Chrome-for-Testing 147.0.7727.50 (binary sha256
  `0ba87684df0afc11faaea40ac57bd2f1d68b67191443b38215a36b90e6f08848`), device
  scale 1, a 640x480 viewport.
- Script: `tools/qualification/capture_multicol_sizes_oracle.py` (sha256
  `486906f3e399d307c286e401808581af9f4dcc477ead4de0dc1192f29e1b1652`), which
  holds the cases and uses `capture_grid_ratio_oracle.py`.
- Runs: twice on 25 December 2026, in a network namespace with only the
  loopback interface. The two results were the same bytes (sha256
  `91deb2a27ddae875373373dc1fa6da3663bf1c5de11d7d945ab43ab6551121dd`).

The cases are original. To record them again:

```bash
python3 tools/qualification/capture_multicol_sizes_oracle.py --chrome <pinned chrome>
```
