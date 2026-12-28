# Layout: pages of columns in columns that never finished

Owner: engine layout (`div-layout`).

**Cause.** The pages that were reported did end, given the memory: their fragments multiplied. A box that is higher than a column is laid out once and cut into pieces, and each piece kept copies of all the columns in it, also of those that stand in other pieces. Each level of columns multiplied the fragments by its number of columns. `check-retained-layout`, which the tests of `div-layout` use, does each of these layouts again. Four things made more columns than Chrome has on top of that:

- the columns of a nested container that go on in the next column were left in one long row where a flex box or a spanner is inside, so each piece had all of them;
- `row-gap` was counted between rows that stand in different columns around them (901 pieces instead of 73 on page 20173);
- borders and padding that are repeated in each piece (`box-decoration-break: clone`) and almost as high as the column left 0.09 px of content in each (2,134 columns instead of 200 on page 30300). Chrome takes at least 1 px;
- a table without a height was as high as its `max-height`, and `max-height: 100%` without a height around it is 33,554,432 px. This was wrong without columns too: `display: table; max-height: 50px` was 50 px high around 20 px.

The review of the first repair found more:

- one loop really was endless. Columns that are balanced around nothing are 0 px high, and the loop for content that overflows them took 0 px each time (`empty-vertical`, more than 6 GB in 3 s);
- a percentage `height` or `max-height` of columns without a height to take it of counted as 0. So `<div><div style="column-count: 2; height: 100%">` made columns 1 px high around 300 px, without any nesting (Chrome: 150 px, two columns). `max-height` was also left out where columns have a `height`;
- a size that a flex container had decided was left out where the columns have a `height`;
- the first repair left out `break-inside: avoid`, which still multiplied;
- it lost boxes: some that had a rect before had none (`place-*`), and on one page a column repeated the first row (`place-next-row`).

After the merge two tests of `sp13r_multicol_tests.rs`, which had not been run, failed. Neither said where its expectation came from. Their boxes are recorded now (`layout-*`), and both expectations were wrong:

- `overconstrained_cloned_decoration_makes_content_progress_per_column`: 10 px of content beside edges of 10 px in columns of 5 px are 10 columns with a piece of 11 px in Chrome, as in Div now, not 2;
- `nested_spanner_continuation_keeps_leaf_overflow_in_its_owned_row`: the last box stands once in Chrome, 50 px below the top of the second column, as in Div now. The test wanted a piece above the top of its column. That was one of ten copies in columns of the row that Chrome does not have there.

The second case also showed that a nested container without a height that breaks before a row of its columns was only as high as its rows (40 px). In Chrome that piece fills the rest of the column (50 px, `layout-spanner-row`). `block.rs` does so now. Both tests compare the place and size of each piece.

Twelve more cases (`spanner-*`) are variations of the second one: a spanner directly in the nested container, edges, a height, limits, balanced columns around it, a box that can break below it. Chrome fills the column in all of them where the columns around have a given height and `column-fill: auto`, or up to the container's own height or limit. Div has none of the twelve wholly right, with or without this change, which moves nothing in them: mostly it moves the whole container to the next column, or repeats what stands above the spanner there.

The rule for `max-height` of tables also made two cases of `multicol-sizes-v1` right that were named gaps (`vertical-table-vertical-lr-empty-maximum` and `-rl-`), so they are out of its list: 46 of 1,044 are left.

**A broken image with columns.** The full page comparison lost `css_multicol/multicol-on-broken-image-alt-text` at all four scales. The columns repair did not cause it, as undoing it changes nothing in that box: 82afcf1e, between f630f2ad and ffac2b90, had made each `img` a replaced element that the engine has not marked as showing its fallback content. The page holds that content as children of an `img` without the mark, so the inline image became one box of 300 by 200 px and its red background was painted. Children of an `img` are only ever its fallback content, so an `img` that has some is not replaced now, with or without the mark (`scroll_area.rs`). This was not about columns: each inline `img` with children and without the mark was painted as a box.

Images that an app makes have the mark, but `columns` on one with an alternative text was wrong as well: its text and icon were laid out in columns, and the image was 3 px high. Chrome takes no columns there (`image-*`, nine cases), and Div does not now (`image_fallback.rs`).

**Limits of the tests.** `nested_columns` ended the process when a case took more than 5 s, which happened on a busy machine. It and `column_work_tests.rs` count the bytes on the heap now (`heap_limit.rs`): the limit is 512 MB for a case, where all of them need 21 MB at most, and 2 GB for the random pages, which need 0.27 GB. With the loop of `empty-vertical` put back the test ends at 0.55 GB and names the case. The clock limit is ten minutes, for a loop that keeps nothing; the slowest case takes 0.7 s.

**Repair.** `slice_contents.rs`: a piece drops the columns that stand in other pieces, before it copies and changes them. When the columns of the container are final, each box that is in none of the pieces is put back into the first one. Other boxes stay as they were: dropping them too was measured and lost 103 comparisons of `css_break` and `css_multicol`, because older code paints from those copies. In `block.rs`, columns take a size without a base as automatic and a limit without one as none, and follow the size that their container has decided, like other boxes.

| Page (random test in `column_work_tests.rs`) | Fragments before | after | Layout before | after |
| --- | ---: | ---: | ---: | ---: |
| 10292 | 363,504 | 954 | 2.9 s | 0.02 s |
| 20173 | 39,496 | 2,216 | 0.62 s | 0.03 s |
| 30300 | 50 | 492 | 2.9 s, 1.7 GB | 0.01 s |
| 40223 | 112,359 | 6,087 | 0.79 s | 0.05 s |
| 494 | 429,467 | 3,324 | 3.8 s | 0.07 s |

The slowest of seven layouts, each page alone, in optimised builds of f630f2ad and of this change. Page 30300 had 50 fragments because boxes were lost there.

`DIV_COLUMN_PAGES` in optimised builds, 5,000 pages at a time under a limit of 300 s and 9 GB, six threads: pages 3,000,000 to 3,020,000 of the final code, 140,000 layouts, the slowest 0.44 s. Pages 30,000 to 35,000 have the slowest page that is known, 31010: 0.87 to 0.90 s alone, before and after the review, but 1.05 s next to another job, where the test fails on its limit of one second. Its 15,352 fragments do not explain that time. The process takes up to 3.6 GB for 5,000 pages, all together; what it keeps was not looked into.

**Chrome.** `tests/fidelity/fixtures/nested-columns-v1` has the client rects of 528 boxes in 118 cases, chosen for these faults, recorded twice with the same result by `tools/qualification/capture_nested_columns_oracle.py` in Chromium 147.0.7727.50 on Linux (recording f995f193, script 2ba745bc, `chrome` 0ba87684, SHA-256; the 95 cases of recording 297c0d65 came out byte for byte the same). Div has the rects of 287 boxes; the test lists the others. In the 91 of those 95 cases that f630f2ad finishes in 4 s, 153 of 370 boxes were right and 221 are. Each part of the repair was undone alone, and a test failed each time.

5,416 other random pages in the sizes of tests and of normal pages, without text, that Chrome and all versions finish: of 51,557 boxes, 11,237 were right in f630f2ad, 11,498 after the first repair and 11,979 are now. 481 pages come closer to Chrome than in f630f2ad and 17 are further away. Five of these were made smaller. They have a flex box, a table or a percentage height around or on the columns, and none was all right before, but two (2428, 51292) have a box less right now: a flex box takes too small a least height from columns with `column-fill: auto`. 499 boxes that have a rect in Chrome have none, where 1,184 had none. Chrome itself does not finish some of these pages in 4 s, and took 15 GB on one.

**Pages.** The page comparison with page list v35, f630f2ad against the final code, for `css_multicol`, `css_break`, `css_sizing`, `css_flexbox`, `css_position`, `css_overflow`, `css_display`, `css2_floats` and `css_box`: 20,348 comparisons, none lost, 9 now exact (`box-decoration-break-clone-035-crash`, `firefox-bug-1693616-001-crash`, `-002-crash`). `css_grid`, `css_backgrounds` and `html_dialog`: 7,868 comparisons, none changed. The piece that fills its column (`layout-spanner-row`), ffac2b90 against 943c7a5e, for `css_multicol` and `css_break`: 8,056 comparisons at scales 1, 1.25, 1.5 and 2, none changed. With the repair of the broken image and next d6df63c6, f630f2ad against the result, for these two areas and the pages with "broken", "alt", "image", "img" or "replaced" in their name: 9,540 comparisons, none lost, 10 now exact, 6 closer; `multicol-on-broken-image-alt-text` is exact at all four scales. `crashtests_float-multicol-crash` has 92 wrong pixels instead of 88 at 1.25 and 122 instead of 114 at 1.5, and is now exact at 2; ffac2b90 had the same numbers. The page is a select of 20 by 3 px, whose arrow was written again in that range; whether that is the cause was not tested. These are subsets, not a census result.

## Remaining

`crates/divui/tests/nested_columns.rs` names the boxes that Div still breaks differently:

- columns that are 1 px high in Chrome: `max-height: 0`, and no room left below a spanner. Div gives them the full height;
- padding and spanners higher than the column;
- a nested container with a spanner inside, whose pieces have no height;
- boxes inside a piece that repeats its edges, or in columns laid out for a higher column. Div cuts them where they stand and does not break them again. Two of them have no rect (`clone-over-avoid-child`);
- `column-fill: auto` without a height: Chrome puts all in the first column, Div balances. The smallest height of such columns in a flex box comes out too low for the same reason;
- later rows of a container that starts low in a column keep the height of the first one. So a box in a row that goes to the next column whole, because nothing of it fits below a spanner, is as high as the room was there (`layout-spanner-row`: 10 px, Chrome 100 px). What is in it stands where Chrome has it;
- a nested container with a spanner of its own that has little room below it (`spanner-*`);
- `max-height` as a percentage in a flex box without a height (`basis-flex-limit-only`).

Not in that list:

- `min-height` more than `max-height` without a `height`: the columns are as high as `max-height`;
- boxes of another writing mode than the columns around them are broken, and Chrome keeps them whole;
- boxes in columns whose own height is 0 can have no rect (pages 598, 801, 2680, 51140 and 52809 of the review had one before).

The work still grows with the square of the pieces where columns of a few pixels hold a table, a flex box or a grid with columns inside, a spanner directly in a nested container, or repeated edges and a spanner. Of 3,000 pages with such columns, 13 gave no result in 3 s (47 before), and of 3,000 with normal sizes one (21 before). Alone, 13 of these 14 end after 2 to 13 s. Page 1279 takes more than 9 GB, so it is not known whether it ends; Chrome does not finish it either.

A piece still copies the other boxes of its container, so work grows with the number of pieces times those boxes.
