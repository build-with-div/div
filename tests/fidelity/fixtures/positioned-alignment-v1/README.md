# positioned-alignment-v1

Pinned Chromium's rectangles for 365 absolutely positioned boxes with
`justify-self` and `align-self`, between two insets: in blocks, flex
containers and grids, in both directions and in a vertical writing mode, with
automatic and definite sizes, margins, and sizes that overflow the insets or
the containing block. The native test
`crates/divui/tests/grid_layout_oracle.rs` builds the same boxes from the same
declarations and requires the same rectangles, exactly.

`chromium-linux.json` has the format of `grid-layout-v1`. There is no text.

## Provenance

- Chromium: the pinned Linux Chrome-for-Testing 147.0.7727.50 (binary sha256
  `0ba87684df0afc11faaea40ac57bd2f1d68b67191443b38215a36b90e6f08848`), device
  scale 1, a 640x480 viewport.
- Script: `tools/qualification/capture_positioned_alignment_oracle.py` (sha256
  `559cf61e2e8f370da03bfd89df6f2c6efe4788cec0b4119a8aff0d8a927bc6fa`), which
  holds the cases and uses `capture_grid_layout_oracle.py`.
- Runs: twice on 25 December 2026, in a network namespace with only the
  loopback interface. The two results were the same bytes (sha256
  `2d7e9b2f78d087c656d91791e91a4ded41918259f70eed0080a10ae6b3927b27`).

The cases are original. To record them again:

```bash
python3 tools/qualification/capture_positioned_alignment_oracle.py --chrome <pinned chrome>
```
