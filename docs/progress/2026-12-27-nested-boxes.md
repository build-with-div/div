# Layout: boxes nested in their own kind

Owner: engine layout (`div-layout`).

- **`nesting_depth` ran for more than an hour in `rust-parity`** (pull request 235, cancelled). Not the runner, its fonts or a lock: the set of packages. `div-engine`'s dev-dependency on `div-layout` has the feature `check-retained-layout`, and `rust-parity` tests `div-engine` and `divui` in one command, so Cargo builds `divui`'s tests with it too. Then every layout is compared with one that keeps no results, where a grid, a table or an inline flex box that measures its content and then lays it out doubles the work below it: 32 levels are 2^32 steps. With `-p divui` alone the feature is off, and the test took 0.4 s. An app never has the feature.
- **The comparison has a limit** (`retained_check::unkept_work`): after 16,384 results and 8 more for each box of the page, the full layout keeps results of its own. That is a count, not a clock. The busiest page in the layout tests of `div-layout`, `div-engine` and `divui` that were measured takes 44,127 with 15,651 boxes, where the limit is 141,592; so they are still compared with nothing kept at all. Only boxes nested on purpose reach it.
- **`display: table-cell` boxes in each other without a table** doubled the work with each level (1,536 results at 9 levels, now 38; 4 more for each level). No result was kept for a box beside or in an anonymous table, although only the list of its parent's children is another one there. Captions took quadratic work and are now the same.
- **Multi-column boxes in each other** doubled it too (768 results at 9 levels, now 48). A container lays its content out to find the column height and again at that height, and no result inside a fragmentainer was kept. Now they are, for the pass that made them.

The results are the same: `LayoutCache` compares each layout with one that keeps nothing in the crate's tests, now also for random pages of stray table parts and columns (`changed_nested_boxes_lay_out_like_new_ones`; 480 more pages, 6,240 layouts, were compared by hand with `DIV_LAYOUT_PAGES`) and for five kinds of nested columns. `nested_boxes_tests.rs` counts work, not time. `Document` now allows 20 levels of the last two kinds, for their stack; it said ten, for their time.

Verify: `cargo test -p div-layout`; `cargo test -p div-engine -p divui --features divui/async,divui/http,divui/testing --test nesting_depth`.

## Remaining

- Nested columns take work that grows with the square of the depth, not in proportion to it: each box is measured once for every column height around it.
- Where the content fills the columns, each level doubles the fragments, and that is the page. Each level also walks all fragments below it again for each column, which costs seconds in a debug build from six levels of three filled columns on. That needs fragments that know their own extent, not a kept result.
- The stack limits of the last two kinds are measured in debug builds only: on Windows 40 levels of cells and 26 of columns draw, 48 and 28 overflow.
