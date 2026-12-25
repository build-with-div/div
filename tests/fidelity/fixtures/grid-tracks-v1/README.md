# grid-tracks-v1

Pinned Chromium's grid tracks and grid items for 676 grid containers: collapsed
`auto-fit` tracks, percentage sizes in tracks that depend on their content,
percentage tracks and gutters, the number of `auto-fill` and `auto-fit`
repetitions, and the minimum contributions of items. The native test
`crates/divui/tests/grid_tracks_oracle.rs` builds the same boxes and requires
the same rectangles, exactly.

`chromium-linux.json` holds a grid for each case: its `style`, its `columns`
and `rows` (a track list, or a list of track lists and of pairs of
`auto-fill` or `auto-fit` and a track list), its `items` (declarations, and
the size of the block inside), and the pairs of grid lines to probe. Under
`chromium` are the results:

- `grid`: the grid's `getBoundingClientRect()` (`x`, `y`, `width`, `height`);
- `tracks`: the used `grid-template-columns` and `grid-template-rows`;
- `items`: the rectangle of each item;
- `column-areas`, `row-areas`: the position and size, in the axis, of an empty
  absolutely positioned box in the grid area between each pair of lines.

An `inline-grid` sits on the baseline of a line of text, which depends on the
font, so the test compares positions relative to the grid. The boxes use no
text.

## Provenance

- Chromium: the pinned Linux Chrome-for-Testing 147.0.7727.50 (binary sha256
  `0ba87684df0afc11faaea40ac57bd2f1d68b67191443b38215a36b90e6f08848`), device
  scale 1, a 640x360 viewport.
- Script: `tools/qualification/capture_grid_tracks_oracle.py` (sha256
  `a668473d76c1d36375a3f77df0e63a4b4187e540795f9f1cc45110bcf9eb963c`), which
  holds the cases.
- Runs: twice on 24 December 2026, in a network namespace with only the
  loopback interface. The two results were the same bytes (sha256
  `550e951e47ad9b051ede6956c060b6ce2d718a6edaa651c0a57653931298413f`).

The cases are original. To record them again:

```bash
python3 tools/qualification/capture_grid_tracks_oracle.py --chrome <pinned chrome>
```
