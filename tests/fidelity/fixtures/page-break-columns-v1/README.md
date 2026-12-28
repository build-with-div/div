# page-break-columns-v1

Which values of `break-before`, `break-after`, `break-inside` and of the older
`page-break-*` count for the columns of a multi-column box on the screen: 70
trees with the boxes that pinned Chromium gives them. Only `column` ends a
column, and only `avoid` and `avoid-column` keep something together: the values
for pages do nothing there. The native test `crates/divui/tests/grid_layout_oracle.rs`
(`only_breaks_for_columns_end_a_column`) lays out the same trees.

## Provenance

- Chromium: the pinned Linux Chrome-for-Testing 147.0.7727.50 (binary sha256
  `0ba87684df0afc11faaea40ac57bd2f1d68b67191443b38215a36b90e6f08848`), device
  scale 1, a 640x480 viewport.
- Script: `tools/qualification/capture_page_break_columns_oracle.py`, which
  holds the cases and uses `capture_grid_ratio_oracle.py`.
- Runs: twice on 27 December 2026, in a network namespace with only the
  loopback interface. The two results were the same bytes (sha256
  `95ddede095ca2e5d18b6186a73e52aa7f88bb84a958f11897c392b9a2e24b408`).

`div-gaps.json` names the cases in which Div differs, and why.

The cases are original. To record them again:

```bash
python3 tools/qualification/capture_page_break_columns_oracle.py --chrome <pinned chrome>
```
