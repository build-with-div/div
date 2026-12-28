# Layout: boxes nested in their own kind

Owner: engine layout (`div-layout`).

- **`nesting_depth` ran for more than an hour in `rust-parity`** (pull request 235, cancelled). Not the runner, its fonts or a lock: the set of packages. `div-engine`'s dev-dependency on `div-layout` has the feature `check-retained-layout`, and `rust-parity` tests `div-engine` and `divui` in one command, so Cargo builds `divui`'s tests with it too. Then every layout is compared with one that keeps no results, where a grid, a table or an inline flex box that measures its content and then lays it out doubles the work below it: 32 levels are 2^32 steps. With `-p divui` alone the feature is off, and the test took 0.4 s. An app never has the feature.

  Reproduced at b935bf33 on Linux, with the fonts of a development machine and `cargo test --package div-engine --package divui --features "divui/async divui/http divui/testing" --test nesting_depth`, one kind at a time through `DIV_TEST_NESTING`. The other ten kinds take 0.05 to 0.17 s at every depth.

  | Kind | 8 | 12 | 14 | 16 | 18 levels |
  | --- | ---: | ---: | ---: | ---: | ---: |
  | grids | 0.3 s | 2.4 s | 9.0 s | 37.6 s | over 40 s |
  | inline grids | 0.2 s | 2.1 s | 8.2 s | 25.1 s | over 40 s |
  | tables | 0.1 s | 0.4 s | 2.0 s | 4.1 s | 16.9 s |
  | inline flex | 0.1 s | 0.2 s | 0.5 s | 2.1 s | 7.8 s |

- **The comparison has a limit** (`retained_check::unkept_work`): after 16,384 results and 8 more for each box of the page, the full layout keeps results of its own. That is a count, not a clock. In all tests of `div-layout`, `div-engine` and `divui`, counted on Windows, only `nesting_depth` and the test of the limit reach it. The busiest other page, in `calc_sizing_oracle`, takes 44,127 with 15,651 boxes, where the limit is 141,592; so every other page is still compared with nothing kept at all.
- **`display: table-cell` boxes in each other without a table** doubled the work with each level (1,536 results at 9 levels, now 38; 4 more for each level). No result was kept for a box beside or in an anonymous table, although only the list of its parent's children is another one there. Captions took quadratic work and are now the same.
- **Multi-column boxes in each other** doubled it too (768 results at 9 levels, now 48). A container lays its content out to find the column height and again at that height, and no result inside a fragmentainer was kept. Now they are, until the end of the pass that made them.

The results are the same: `LayoutCache` compares each layout with one that keeps nothing in the crate's tests, now also for random pages of stray table parts and columns (`changed_nested_boxes_lay_out_like_new_ones`; 480 more pages, 6,240 layouts, were compared by hand with `DIV_LAYOUT_PAGES`) and for five kinds of nested columns. Those pages rarely reuse a result inside a column: with the column height left out of the key, they all still passed. `changed_columns_lay_out_like_new_ones` has six pages of nested columns that fail with it, or with the outer column height, left out; `the_key_has_all_of_the_place_in_the_columns` covers all four values. In an optimised build about 3,200 more such pages, some 22,000 layouts, gave no difference. `nested_boxes_tests.rs` counts work, not time. `Document` now allows 20 levels of the last two kinds, for their stack; it said ten, for their time.

Verify: `cargo test -p div-layout`; `cargo test -p div-engine -p divui --features divui/async,divui/http,divui/testing --test nesting_depth`.

Results at 73419f4b, against b935bf33:

- `nesting_depth` on Linux with the packages and features of `rust-parity`: passed in 18.5 s. So did 76 of the 79 `divui` test targets that the cancelled job had not reached; `popup_windows`, `x11_focus` and `windows_accessibility` were left out there.
- All library and integration tests of `div-layout`, `div-engine` and `divui` on Windows with the comparison on: 7,960 passed, none failed, 12 ignored.
- A subset check, not a census: no page changed in 8,056 comparisons of `css_multicol` and `css_break`, nor in 11,368 of `css_flexbox`, `css_grid`, `css_display` and the pages with "table" in their name, at scales 1, 1.25, 1.5 and 2. Eight more have no recorded frame. Both sides were measured with page list v35, whose pages are those of v36, because the frames are recorded under it.

The cause was also switched off alone: at b935bf33 on Windows, `div-engine` and `divui` tested together take 11.9 s for 16 grids and 2.2 s for 16 tables. With only `features = ["check-retained-layout"]` taken out of `crates/div-engine/Cargo.toml`, both take 0.02 s, and 32 grids 0.03 s.

## Remaining

- A `fieldset` with columns inside another one still doubles the work with each level (10,239 results at 12 levels), as before: no result is kept for a box below a context that gives its parent another style and columns. `Document` says to keep those below ten levels.
- Some small pages of columns in columns do not finish in 6 s in an optimised build and take gigabytes of memory, with and without the results kept in columns. Four of about 3,200 random pages do. To see one: `DIV_LAYOUT_PAGES=10292..10293 cargo test -p div-layout --lib changed_columns` (watch the memory). A column box at most 13 px high holds two more levels of columns there. The page does not finish on b935bf33 either. Repaired on 28 December: [2026-12-28-endless-columns.md](2026-12-28-endless-columns.md).
- Nested columns take work that grows with the square of the depth, not in proportion to it: each box is measured once for every column height around it. To get rid of that, a layout has to say that no break and no percentage in it looked at the column height, so that its result also serves another height. Every algorithm that breaks would report it, which is more than this change.
- Where the content fills the columns, each level doubles the fragments, and that is the page. Each level also walks all fragments below it again for each column, which costs seconds in a debug build from six levels of three filled columns on. That needs fragments that know their own extent, not a kept result.
- The stack limits of the last two kinds are measured in debug builds only: on Windows 40 levels of cells and 26 of columns draw, 48 and 28 overflow.
