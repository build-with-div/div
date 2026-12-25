# grid-tracks-v1

Pinned Chromium's grid tracks and grid items for 1,104 grid containers: collapsed
`auto-fit` tracks, percentage sizes in tracks that depend on their content,
percentage tracks and gutters, the number of `auto-fill` and `auto-fit`
repetitions, the minimum contributions of items, tracks with a fixed minimum,
flexible tracks and their rounding, the minimum and maximum sizes of items, and
items that overflow their area. The native test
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
  `8c8b357c920f632ba1c5da78a1d85fc63114735632c22db18a730e2197b39cd2`), which
  holds the cases.
- Runs: twice on 25 December 2026, in a network namespace with only the
  loopback interface. The two results were the same bytes (sha256
  `3859d966615f67bf91dee11afd67fef91918335608074142f01144a43b529e2f`).

The cases are original. To record them again:

```bash
python3 tools/qualification/capture_grid_tracks_oracle.py --chrome <pinned chrome>
```
