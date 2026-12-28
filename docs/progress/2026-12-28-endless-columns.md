# Layout: pages of columns in columns that never finished

Owner: engine layout (`div-layout`).

**Cause.** The pages were not endless: they multiplied. A box that is higher than a column is laid out once and cut into pieces, and each piece kept copies of all the columns in it, also of those that stand in other pieces. Each level of columns multiplied the fragments by its number of columns. `check-retained-layout`, which the tests of `div-layout` use, does each of these layouts again. Four things made more columns than Chrome has on top of that:

- the columns of a nested container that go on in the next column were left in one long row where a flex box or a spanner is inside, so each piece had all of them;
- `row-gap` was counted between rows that stand in different columns around them (901 pieces instead of 73 on page 20173);
- borders and padding that are repeated in each piece (`box-decoration-break: clone`) and almost as high as the column left 0.09 px of content in each (2,134 columns instead of 200 on page 30300). Chrome takes at least 1 px;
- a table without a height was as high as its `max-height`, and `max-height: 100%` without a height around it is 33,554,432 px. This was wrong without columns too: `display: table; max-height: 50px` was 50 px high around 20 px.

**Repair.** `slice_contents.rs`: a piece drops the columns that stand in other pieces, before it copies and changes them, and what would be in no piece is put back. Other boxes stay as they were: dropping them too was measured and lost 103 comparisons of `css_break` and `css_multicol`, because older code paints from those copies.

| Page (random test in `column_work_tests.rs`) | Fragments before | after | Layout before | after |
| --- | ---: | ---: | ---: | ---: |
| 10292 | 363,504 | 957 | 2.9 s | 0.02 s |
| 20173 | 39,496 | 2,216 | 0.62 s | 0.03 s |
| 30300 | 50 | 50 | 2.9 s, 1.7 GB | 0.01 s |
| 40223 | 112,359 | 6,087 | 0.79 s | 0.08 s |
| 494 | 429,467 | 2,001 | 3.8 s | 0.04 s |

The slowest of seven layouts, each page alone, in optimised builds of f630f2ad and of this change.

`DIV_COLUMN_PAGES=0..42000` in optimised builds, in nine runs under a limit of 200 s and 8 GB each: 294,000 layouts, all below a second with six at a time. The slowest is page 31010 step 5 with 0.91 s; in the first 25,000 pages it is 15759 step 5 with 0.47 s. The test process takes about 3.4 GB after 5,000 pages, all together; before the repair it was 3.0 GB after 1,500, and page 494 alone took 1.7 GB. What it keeps was not looked into.

**Chrome.** `tests/fidelity/fixtures/nested-columns-v1` has the client rects of 322 boxes in 70 cases, chosen for these faults, recorded twice with the same result by `tools/qualification/capture_nested_columns_oracle.py` in Chromium 147.0.7727.50 on Linux (recording 37c9ab97, script a324050b, `chrome` 0ba87684, SHA-256). Div has the rects of 169 boxes; the test lists the other 153. In the 67 cases that f630f2ad finishes with 6 GB it was 122 of 271 boxes and is 163, none worse. On 3,021 random pages without text, 53 more pages come closer to Chrome and none is further away. Chrome itself does not finish some of these pages in 4 s, and took 15 GB on one.

**Pages.** `subset.py` for `css_break` and `css_multicol` with page list v35, f630f2ad against 8fcef919: 8,056 comparisons, none lost, 9 now exact (`box-decoration-break-clone-035-crash`, `firefox-bug-1693616-001-crash`, `-002-crash`). `css_sizing`, `css_flexbox`, `css_position`, `css_overflow`, `css_display`, `css2_floats` and `css_box`, for the change in `table.rs`: 12,292 comparisons, none changed. These are subsets, not a census result.

## Remaining

`crates/divui/tests/nested_columns.rs` names the boxes that Div still breaks differently. In the 67 cases they were different before too:

- columns that are 1 px high in Chrome: `max-height: 0`, and no room left below a spanner. Div gives them the full height;
- padding and spanners higher than the column;
- a nested container with a spanner inside, whose pieces have no height;
- boxes inside a piece that repeats its edges, or in columns laid out for a higher column. Div cuts them where they stand and does not break them again;
- `column-fill: auto` without a height: Chrome puts all in the first column, Div balances;
- later rows of a container that starts low in a column keep the height of the first one. One box of page 9031 is in 573 pieces where Chrome has 35;
- three boxes with repeated edges (`clone-over-avoid-child`, `clone-over-columns`) and five of page 30300 have no rect, as before, where Chrome has up to 200 pieces of one. The page ends now, but it is not right there.

A piece still copies the other boxes of its container, so work grows with the number of pieces times those boxes.
