# Layout review fixes: out-of-flow boxes (25 December 2026)

Branch `fix/layout`. All seven findings of the review held.

- **Top layer:** only the root holds a modal dialog now, also inside multicol containers, tables, row groups, rows, positioned inlines and children of `display: contents`.
- **Boxes that were lost:** a fixed box or dialog inside an absolutely positioned child of a positioned flex, grid or inline multicol container got no box at all. `out_of_flow.rs::layout_held_children` passes it on.
- **Grid:** a fixed or modal direct child of a grid was off by the grid's border and padding.
- **Percentage heights** inside an absolutely positioned box with a `min-content`, `max-content` or `fit-content` height behave as `auto`, also when `min-height` or `max-height` changes the box. Multicol, grid and fieldset boxes with such a height no longer collapse to 0.
- **Grid rows:** an item with a percentage height in an indefinite grid contributes its content's height to its row. An item sized by its content no longer grows `minmax(auto, <length>)` rows past their maximum (horizontal grids and items).
- **Auto scrollbars:** the second layout is skipped when it can't make the box wider.
- **Evidence:** `tests/fidelity/fixtures/oof-layout-v1`, 135 cases from pinned Linux Chromium 147, two runs byte-identical. `divui --test oof_layout_oracle` replays them; before the fix 76 cases differed.
- **Named gaps** (`div-gaps.json`, 6 cases):
  - `opacity` below 1 wrongly makes a containing block in block, table and inline multicol layout (3 cases);
  - an absolutely positioned child of a `table` is laid out in flow;
  - a spanning item grows a row past its fixed maximum when the rows' maximums differ (closed by the merge of grid-1x);
  - in a grid with a definite height, a percentage-height item gives its auto row nothing (closed by the merge of grid-1x).
- **Subset `css_grid` against `next`** (SUBSET CHECK, NOT A CENSUS RESULT): 8 better, 24 now exact, 4 worse, none lost. The four are `reference_replaced-element-015-ref`, already wrong before: an SVG image with only a ratio is measured 300px wide in a 100px grid item.
- **Subset `css_multicol` and `css_position`:** no change in 3880 comparisons.
- **Clean-up:** nested content-sized scrollers are still laid out twice per level; `block.rs` keeps its own copy of the held-children loop.
