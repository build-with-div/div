# Frame costs outside raster, 29 December 2026

## Outcome

Windows release medians and ranges across five processes at each end
of the series. Frame CPU excludes raster, presentation and an active
accessibility adapter. Other builds ran during these measurements.
The sections below give the individual comparisons and work counts.

| Case | Initial `c5f3538d1` | Final `fd6d39774` | Goal |
| --- | ---: | ---: | ---: |
| Board, CPU ms | 14.323 [13.672, 15.625] | 9.766 [9.766, 10.417] | <4 |
| Page first bitmap, elapsed ms | 421.604 [397.540, 449.438] | 433.372 [402.372, 439.686] | <600 |
| Page working set, MB | 166.1 [165.7, 166.3] | 150.4 [150.1, 150.7] | 108.5 |
| Page scroll, CPU ms | 10.254 [9.766, 12.207] | 0.977 [0.977, 0.977] | <3 |
| List scroll, CPU ms | 1.339 [1.339, 1.451] | 1.116 [1.004, 1.228] | <1.5 |
| Typing, CPU ms | 0.234 [0.234, 0.234] | 0.234 [0.156, 0.234] | <1.5 |

Startup, list scrolling and typing already met their time goals in
this benchmark. Startup and typing showed no measurable speedup.
In a separate window application test, 2,500 empty callbacks returned
2,500 frames for presentation at `90c1a1916` and zero at `fd6d39774`.

The board reuses 950 item layouts per update, but recording still
walks the entire grid. Recording alone took 6.722 ms elapsed
[6.611, 6.997] in the final series. Reaching 4 ms needs paint records
that survive layout, with placement and clipping checked on reuse.
Reducing page memory further calls for smaller fragment records.
With accessibility active, scrolling still changes 28,001 node bounds
per step. Moving those bounds into scroll container coordinates would
require changes to the tree and tests against the platform adapters.

## Method

`cargo test --locked --release -p div-components --test scene_cost -- --ignored --nocapture`
runs a headless comparison. Use the same test and row helpers on both
revisions. The baseline engine is `c5f3538d1`. The row helpers come from
the existing list benchmark. The cases exercise the same kinds of updates
as the window workloads with their own data and font selection. The
windowed list uses the known viewport height. The typing case grows a
line of text and rewraps a paragraph. It does not dispatch keyboard input.

Start five fresh processes. Within each, take the median of five batches
of equal length per case, including all row changes in the list. Report
the median and range of those five process medians. Windows thread CPU
time is quantized, so the phase breakdown uses elapsed time. Page startup
includes mounting, an update and one software bitmap. Memory is process
working set after that bitmap. Frame batches use `advance_frame` and
exclude raster, presentation and an active accessibility adapter. The
callback case measures only scheduling and running an empty callback.
The window path is measured separately below.

For exact comparisons, set `DIV_FRAME_DUMP` to a fresh directory on each
revision for the first process. This adds a PNG and client rectangles
before and after each batch, outside the timed intervals. Repeat with
`DIV_STYLE_DUMP` set to a fresh file as well. This second command runs
the 300 existing styled pages with three states each, dumping all ten
computed styles per state. Compare each pair of files byte for byte.
These checks measure equivalence across revisions. They do not establish
renderer qualification.

## Building hit-test geometry on demand

The page never laid out a row during the 160 scroll steps. Even so,
the baseline spent 6.865 ms per step in scene and other update work,
including the hit-test walk. An earlier sampling profile also placed the
walk first for scrolling. The board spent 8.209 ms recording and 5.872 ms
in layout, which included building hit-test geometry.

`div-engine/src/hit_map.rs` now invalidates the pointer entries, client
rectangles and box transforms together at the old rebuild points. Their
first reader runs the same fragment walk and shares all three results.
The next invalidation clears the entries and keeps their capacity. Where
layout has temporarily overridden styles, including embedded HTML in SVG,
the walk still runs with those styles installed.

This saves work when several frames pass without a geometry read. A
resting mouse, an intersection observer or a screen reader that asks for
bounds every frame can still pay for the walk every frame. The first
geometry read can take longer. The unit test changes the scroll offset,
transform and height and checks both point targets and client geometry.

### Measurements

Windows release, milliseconds unless stated otherwise. Brackets give the
minimum and maximum. Counts are layouts and recordings per batch, equal
on both revisions.

| Case | Before | Deferred | Counts |
| --- | ---: | ---: | ---: |
| Page first bitmap, elapsed | 421.604 [397.540, 449.438] | 534.577 [500.724, 605.556] | |
| Page first bitmap, CPU | 421.875 [375, 453.125] | 531.250 [500, 578.125] | |
| Page working set, MB | 166.1 [165.7, 166.3] | 158.7 [158.4, 159.1] | |
| Page, 12 px step, CPU | 10.254 [9.766, 12.207] | 5.859 [5.859, 6.836] | 0/32 |
| Board, 50 of 1,000 cells, CPU | 14.323 [13.672, 15.625] | 20.182 [17.578, 21.484] | 24/24 |
| List, 12 px step, CPU | 1.339 [1.339, 1.451] | 1.786 [1.674, 2.009] | 30/170 |
| Typing, CPU | 0.234 [0.234, 0.234] | 0.234 [0.234, 0.312] | 200/200 |
| Empty callback, elapsed | 0.000 [0, 0] | 0.000 [0, 0.001] | 0/0 |

The callback times round to zero at this precision. The page's scene and
other update work fell to 0.510 ms [0.465, 0.563]. Other builds ran
concurrently. Even the unchanged recording code took more elapsed time
in the later series, from 8.209 to 12.358 ms on the board and from
1.073 to 1.417 ms on the list. The separate series show no speedup for
those cases or startup.

For a control on the same binary, alternate the order of five pairs
of runs with and without `DIV_FRAME_READ_BOX=1`, with both dumps off.
The extra read of the body's bounding rectangle requires the map after
each step. This includes the query cost and is a separate experiment.

| CPU ms per step | Read every frame | No read |
| --- | ---: | ---: |
| Page | 14.160 [13.184, 16.602] | 5.859 [4.395, 6.836] |
| Board | 18.880 [16.927, 21.484] | 18.229 [16.276, 20.182] |
| List | 1.786 [1.451, 2.009] | 1.786 [1.451, 2.232] |
| Typing | 0.312 [0.234, 0.312] | 0.312 [0.234, 0.312] |

The clearest gain is on long pages that can scroll without reading
geometry. Scroll invalidation still searches descendants for sticky
positions and fixed backgrounds. Recording still dominates the board
and list. Reusing a whole painted subtree across layouts would need
proof that its contents, position, clips, stacking and paint state all
match, including damage tracking. The existing interval reuse path
requires unchanged layout. Skipping an unchanged window presentation
also needs a way to finish a frame callback independently of drawing
and still handle exposure and surface replacement.

### Verification of deferred geometry

Windows release passed 99 focused engine tests and 89 integration tests.
Linux debug at `1b1e8b092` passed 99 and 90 respectively, including
the Linux-only caret reveal test ignored on Windows. The Linux
commands omit `--release`. The full suites, census and coverage were
not run. No demos changed.

```sh
cargo test --locked --release -p div-engine --lib hit_map:: -- \
  removed_nodes:: scroll_into_view:: hit_geometry:: snapshot_scroll_snap_tests:: \
  interaction::tests:: focus_navigation:: text_caret:: accessibility::tests:: range_drag::
cargo test --locked --release --no-fail-fast -p div-engine -p divui \
  --features divui/testing --test accessibility_scroll_ownership \
  --test grid_z_order_hit_testing --test mixed_axis_hit_testing \
  --test projective_hit_testing --test fragmented_client_geometry \
  --test sticky_owned_geometry --test transform_scroll_overflow \
  --test scrolled_frames --test scroll_over_svg --test svg_embedded \
  --test intersection_observer --test fixed_in_scrolled_page \
  --test fixed_background_scroll --test native_scroll_events \
  --test pointer_move_cost --test pointer_removed_target \
  --test touch_and_caret_oracle --test text_control_selection \
  --test focus_navigation_oracle
```

All 930 PNG pairs and all 930 client rectangle file pairs matched byte
for byte. The computed style files also matched, 238,935,875 bytes for
9,000 snapshots. The comparison covers six states per workload and 900
fixture states.

## Checking scroll dependencies once

After deferring geometry, the page still spent most of its frame outside
the timed update phases. The earlier scroll profile showed two searches
through descendants in `Engine::invalidate_scroll`. Every step checked
for sticky boxes owned by the scrollport and for content fixed to the
viewport. Their presence can require layout or repaint, respectively.

`crates/div-engine/src/scroll_dependencies.rs` remembers the last scrollport
where both checks were negative. It checks the dirty flags before a scroll
and before clearing them after recording. A style change, including one
that affects only paint, or a layout discards that answer. A new scrollport
gets its own search. The text control check still runs on every step.

The counter test walks descendants once in 100 consecutive steps, then
again after a header becomes sticky. Other tests change a background
attachment, insert and remove a viewport-fixed box and switch between
nested scrollports. The outer port need not lay out the inner one's
sticky header. Long pages with stable layout gain the most. Scrollers
with sticky or fixed content, alternating scrollports and lists that
replace content at every step still have to search.

### Measurements

The same release procedure as above, with a fresh baseline at
`1b1e8b092`. The page did zero layouts and 32 recordings per 32 steps
in both builds. The first bitmap is below 600 ms and the scroll time is
below 3 ms in this headless run. Memory is still well above half the
original working set. The board still spends 9.347 ms recording and
5.909 ms in layout at the median.

| Case | Before | With reuse |
| --- | ---: | ---: |
| Page step, CPU ms | 4.395 [2.930, 7.324] | 0.977 [0.977, 1.465] |
| Page step, elapsed ms | 5.311 [3.013, 7.266] | 1.201 [0.997, 1.520] |
| Page first bitmap, elapsed ms | 481.635 [400.918, 587.301] | 481.698 [460.629, 537.284] |
| Page working set, MB | 158.5 [158.4, 158.8] | 158.9 [158.5, 159.1] |
| Board, CPU ms | 16.276 [13.021, 18.229] | 15.625 [15.625, 18.880] |
| List, CPU ms | 1.451 [1.228, 2.121] | 1.451 [1.339, 1.674] |
| Typing, CPU ms | 0.234 [0.234, 0.234] | 0.234 [0.234, 0.234] |

### Verification of scroll dependencies

All 930 PNG pairs, 930 client rectangle file pairs and the 238,935,875
bytes of computed styles matched across the two builds. No demos changed.
Windows release passed 62 engine tests and 89 integration tests. Linux
debug at `81c387ca3` passed 62 and 90, including the caret reveal test.
The Linux commands omit `--release`. Full suites, census and coverage
were not run.

```sh
cargo test --locked --release -p div-engine --lib scroll_dependencies:: -- \
  scroll_motion:: scroll_button:: scroll_into_view:: scroll_overflow:: \
  smooth_scroll hit_map:: scroll_notifications::
cargo test --locked --release --no-fail-fast -p div-engine -p divui \
  --features divui/testing --test accessibility_scroll_ownership \
  --test sticky_owned_geometry --test viewport_fixed_scroll_overflow \
  --test transform_scroll_overflow --test wheel_scroll_limits \
  --test keyboard_scroll --test scroll_button_connectivity \
  --test scrolled_frames --test fixed_background_scroll \
  --test fixed_in_scrolled_page --test native_scroll_events \
  --test scroll_driven_styles --test scroll_over_svg \
  --test intersection_observer --test touch_and_caret_oracle
```

## Recording in-flow children

Recording took 9.347 ms of the board's 15.823 ms elapsed per frame
at `81c387ca3`. To locate repeated work, I counted function entries in
one separate run on each build, resetting the counters per recording.
Each of the 121 board recordings had the same counts. The list column
shows the most frequent case, 794 recordings on each build.

| Visits per recording | Board before | Board after | List before | List after |
| --- | ---: | ---: | ---: | ---: |
| Tracked fragments | 4,004 | 4,004 | 545 | 545 |
| Negative z descendants | 4,003 | 0 | 506 | 2 |
| Positioned descendants | 11,003 | 0 | 614 | 2 |
| Source projection transforms | 21,006 | 0 | 1,122 | 6 |
| Negative flex descendants | 3,000 | 0 | 612 | 0 |
| Text glyph calls | 1,000 | 1,000 | 144 | 144 |
| Groups painted directly in order | 0 | 3,001 | 0 | 360 |

`crates/div-paint/src/in_flow.rs` checks the current fragments and
styles before searching for stacking entries. The check stops at
12 levels to bound repeated visits in deep trees. It replaces the four
searches when every descendant is an ordinary box or text fragment
with static position, automatic z-index, full opacity and no authored
projection. Nothing is cached between recordings.

Shallow flex and grid containers with many such items benefit most.
When children need no separate paint phases the recorder visits them
in order. It still tracks every painted fragment. Block decorations,
table backgrounds, column spanners, fragmented flex ordering and
forced-color text backplates retain their separate handling. Layered
and deeply nested pages can pay for a partial check and still need the
original searches.

### Measurements

The same five-process release test without the temporary counters.
Times are milliseconds. Board recording fell by 17% and list recording
by 11%. Unchanged layout code also ran a little faster in the second
series, so some of the difference can come from machine load.

| Case | Before | With the in-flow check |
| --- | ---: | ---: |
| Board, CPU | 15.625 [15.625, 18.880] | 13.672 [13.021, 15.625] |
| Board recording, elapsed | 9.347 [9.071, 11.818] | 7.759 [7.027, 9.321] |
| Board layout, elapsed | 5.909 [5.691, 6.945] | 5.610 [5.328, 6.790] |
| List, CPU | 1.451 [1.339, 1.674] | 1.228 [1.116, 1.339] |
| List recording, elapsed | 1.178 [1.154, 1.414] | 1.052 [1.004, 1.103] |
| Page step, CPU | 0.977 [0.977, 1.465] | 0.977 [0.977, 1.465] |
| Page first bitmap, elapsed | 481.698 [460.629, 537.284] | 439.809 [422.200, 495.181] |
| Page working set, MB | 158.9 [158.5, 159.1] | 158.9 [158.6, 159.2] |
| Typing, CPU | 0.234 [0.234, 0.234] | 0.234 [0.156, 0.234] |
| Empty callback, elapsed | 0.000 [0, 0.001] | 0.000 [0, 0.001] |

Board updates still perform layout and record every frame. Meeting
4 ms will require work on both phases. A reusable paint record would
need to associate a stable subtree with all its paint inputs, including
the parent phase, transforms and clipping. It must revalidate placement
after layout and invalidate both the old and new ink bounds on a move.

### Verification of recording order

The 930 PNGs, 930 client rectangle files and 238,935,875 bytes of
computed styles matched byte for byte. Windows release passed 42 unit
tests and 120 integration tests, with two Linux-only forced color
tests ignored. The damage target had no cases without the platform
feature. Its one test passed with that feature enabled. Linux debug at
`e53250c85` passed 42 unit tests, 122 integration tests and the damage
test. The Linux commands omit `--release` and use the `linux` feature
for the separate damage test. No demos changed. Full suites, census
and coverage were not run.

```sh
cargo test --locked --release -p div-paint --lib in_flow:: -- \
  stacking fragmented_ outline prepaint negative_flex positioned_ opacity_
cargo test --locked --release --no-fail-fast -p div-paint -p divui \
  --features divui/testing --test stacking_ownership --test grid_z_order_tests \
  --test paint_program_replay --test sp11_decoration_phase_tests \
  --test sp12_overflow_clip_tests --test sp13r_multicol_paint_tests \
  --test item_paint_order_oracle --test forced_colors_oracle \
  --test scrolled_frames --test paint_only_changes --test present_damage \
  --test top_layer_paint --test source_layer_program --test text_paint_tests
cargo test --locked --release -p divui --features windows,testing --test present_damage
```

## Sizing fixed grid tracks

In a separate release run at `e53250c85`, timing the grid algorithm
put track sizing first. From the end of placement up to final item
layout it took a median 3.216 ms of 6.984 ms in the grid over 120
board updates. The retained layout counters showed that only 53 boxes
needed layout. But each of the 50 changed items was laid out twice,
once for its contribution to row sizing and again for its final size.
Unchanged items also needed two lookups each.

In `crates/div-layout/src/grid/fixed_tracks.rs`, a grid can now omit
contributions to an axis made entirely of fixed lengths. Each track's
base size and growth limit are already equal. The grid still places
and lays out items, aligns tracks and applies fragmentation breaks.
It still measures for shared baselines, subgrids, percentages, flexible
tracks and intrinsic sizing functions. Each axis qualifies independently,
so a grid with fixed columns and automatic rows can save column work.

| Layout cache counts | Before | After |
| --- | ---: | ---: |
| First board layout, distinct boxes | 1,003 | 1,003 |
| First board layout, layouts in a constraint space | 2,003 | 1,003 |
| Each update, distinct boxes | 53 | 53 |
| Each update, layouts in a constraint space | 103 | 53 |
| Each update, reused results | 1,900 | 950 |

The counts held on every update. The same instrumented run after the
change measured 0.110 ms for track sizing out of 2.866 ms in the grid.
These single-run probes were removed for the frame measurements.

### Measurements

Same Windows release procedure as above. Board layout fell by 26%
and frame CPU by 14%. The ranges for board layout do not overlap.
Recording still costs more than the entire 4 ms target. The page did
zero layouts during scrolling in both builds. Its higher median CPU
time cannot be attributed to grid track sizing on those steps.

| Case | Before | Fixed tracks |
| --- | ---: | ---: |
| Board, CPU ms | 13.672 [13.021, 15.625] | 11.719 [11.068, 15.625] |
| Board layout, elapsed ms | 5.610 [5.328, 6.790] | 4.175 [3.515, 4.915] |
| Board recording, elapsed ms | 7.759 [7.027, 9.321] | 7.701 [7.190, 10.405] |
| Page step, CPU ms | 0.977 [0.977, 1.465] | 1.465 [0.488, 1.465] |
| Page first bitmap, elapsed ms | 439.809 [422.200, 495.181] | 497.041 [404.434, 547.664] |
| Page working set, MB | 158.9 [158.6, 159.2] | 158.9 [158.7, 159.3] |
| List, CPU ms | 1.228 [1.116, 1.339] | 1.228 [1.228, 1.451] |
| Typing, CPU ms | 0.234 [0.156, 0.234] | 0.234 [0.234, 0.234] |
| Empty callback, elapsed ms | 0.000 [0, 0.001] | 0.000 [0, 0.001] |

### Verification of fixed tracks

The new test changes text in one of two cells, then changes alignment
to share a baseline. In each state it compares every fragment field
with a full layout using equivalent `minmax()` tracks that still measure
the items. The counters check that the ordinary case lays out changed
boxes only once. Across builds all 930 PNGs, all 930 client rectangle
files and all 238,935,875 bytes of computed styles matched exactly.
Windows release and Linux debug at `897532b85` each passed 11 unit
tests and 83 integration tests. The Linux commands omit `--release`.
No demos changed. Full suites, census and coverage were not run.

```sh
cargo test --locked --release -p div-layout --lib grid:: -- \
  retained_tests::a_change_lays_out_only_the_boxes_around_it \
  retained_tests::changed_pages_lay_out_like_new_ones
cargo test --locked --release --no-fail-fast -p div-layout -p div-engine -p divui \
  --features divui/testing --test grid_area_name_tests \
  --test grid_auto_placement_cursor_tests --test grid_auto_track_max_tests \
  --test grid_reversed_lines_tests --test grid_text_run_tests \
  --test sp13_e_baseline_tests --test sp13_f_fragmentation_tests \
  --test fragmented_grid_positioned_ownership --test grid_z_order_hit_testing \
  --test grid_layout_oracle --test grid_tracks_oracle --test grid_text_run \
  --test item_paint_order_oracle
```

## Font lookups while recording text

Recording still took 7.701 ms on the board after the grid change.
In a separate release run at `897532b85`, I timed parts of the painter.
Each board recording painted 1,000 text fragments. Median elapsed times
for those fragments together were 3.011 ms in glyph painting, including
0.537 ms resolving the styled font for decorations, 0.428 ms checking
the actual run families for placement adjustments and 0.499 ms building
the logical text blobs. These timings include the probe overhead.
Observing draws for damage cost 1.886 ms across the whole recording,
overlapping the 3.011 ms for text and 2.061 ms for box decorations.

`crates/div-paint/src/text_fonts.rs` skips resolving the decoration font
when neither the text nor its ancestors supply a decoration. Both
decoration phases still run to maintain opacity barriers. Run family
names need checking for turned text, subscripts, aliased text and the
deterministic profile. Other runs can use their existing placement.
The checks use current inputs and keep no state across paints. They
save the most work for many short, undecorated labels. They do not
reduce the number of glyphs recorded or damage checks made.

### Measurements

As a control for changing load I also alternated five pairs of runs
on one binary with both dumps off. A temporary switch forced the
decoration and family lookups in one member of each pair, starting
with forced lookups in odd pairs. The list saved work in recording.
Board recording improved less and the board CPU medians were equal.
Times are milliseconds.

| Paired control | Always look up | Check first |
| --- | ---: | ---: |
| Board CPU | 12.370 [10.417, 13.021] | 12.370 [9.766, 13.672] |
| Board recording, elapsed | 8.034 [6.881, 8.341] | 7.582 [6.006, 8.730] |
| List CPU | 1.339 [1.116, 1.451] | 1.116 [1.004, 1.339] |
| List recording, elapsed | 1.096 [1.010, 1.183] | 0.890 [0.846, 1.068] |
| Page recording, elapsed | 0.827 [0.661, 0.886] | 0.666 [0.606, 0.856] |

The usual five-process comparison below uses separate release builds
without the timers or switch. Unchanged layout code also ran faster
in the second series. The paired control gives less evidence for a
board CPU gain than these separate builds do.

| Case | Before | With the checks |
| --- | ---: | ---: |
| Board, CPU ms | 11.719 [11.068, 15.625] | 11.068 [10.417, 12.370] |
| Board recording, elapsed ms | 7.701 [7.190, 10.405] | 6.657 [6.439, 7.846] |
| Board layout, elapsed ms | 4.175 [3.515, 4.915] | 3.671 [3.603, 3.988] |
| List, CPU ms | 1.228 [1.228, 1.451] | 1.116 [1.004, 1.451] |
| List recording, elapsed ms | 1.035 [0.985, 1.213] | 0.933 [0.863, 1.167] |
| Page step, CPU ms | 1.465 [0.488, 1.465] | 0.977 [0.488, 0.977] |
| Page first bitmap, elapsed ms | 497.041 [404.434, 547.664] | 421.677 [404.723, 440.117] |
| Page working set, MB | 158.9 [158.7, 159.3] | 159.0 [158.6, 159.2] |
| Typing, CPU ms | 0.234 [0.234, 0.234] | 0.234 [0.156, 0.234] |
| Empty callback, elapsed ms | 0.000 [0, 0.001] | 0.000 [0, 0] |

### Verification of font lookups

All 930 images, 930 client rectangle files and 238,935,875 bytes of
computed styles matched byte for byte. The new tests cover both sources
of decorations, removal of an inherited line and changes to the inputs
that affect font-specific placement. Windows release passed 94 unit
tests and 230 integration tests. Three Linux-only cases for emphasis
and forced colors were ignored. Linux debug at `d47df9ba7` passed 94
unit tests and 234 integration tests with the commands below omitting
`--release`. No demos changed. Full suites, census and coverage were
not run.

```sh
cargo test --locked --release -p div-paint --lib text_fonts:: -- \
  decoration_ applied_decorations:: subscript ahem emphasis_ text_painter:: \
  text_control_painter:: ruby_ text_shadow opacity_
cargo test --locked --release --no-fail-fast -p div-paint -p divui \
  --features divui/testing --test text_paint_tests --test paint_program_replay \
  --test sp11_decoration_phase_tests --test source_layer_program \
  --test emphasis_marks_oracle --test ruby_clamp --test text_details_oracle \
  --test text_raster_oracle --test text_selection_oracle --test text_spacing_oracle \
  --test ua_text_sections_oracle --test forced_colors_oracle --test paint_only_changes \
  --test decoration_tests --test wpt_decoration_tests --test sp11_round12_decoration_tests \
  --test sp11_round27_decoration_tests --test sp11_round30_decoration_tests
```

## Assembling grid item fragments

I first checked the duplicate work inside damage observation. In a
separate release probe I repeated a device matrix read and one local
bounds calculation ten times per draw, adding a second bounds calculation
for non-text draws. Dividing the elapsed time by ten gave a median
0.102 ms per board recording over 121 recordings with 2,003 draws each.
This estimates the cost of repeating those operations with warm data.
It is under 1% of frame time. Damage observation stayed unchanged.

The earlier fixed-track probe timed another 1.214 ms per update at the
median from the end of item layout and baseline grouping through the
assembly of the grid's in-flow children. That includes 0.533 ms setting
up the node map and container, 0.400 ms positioning items and 0.232 ms
finding container baselines and transferring the children. The medians
of the parts need not sum to the median total.

On that build a fragment occupied 1,008 bytes. For 1,000 ordinary items
the grid moved the fragments from a vector into a hash map, then into
a vector of pairs with cloned placement data, then into the final
child list. `crates/div-layout/src/grid/item_fragments.rs` instead keeps
the first vector as the child list. The baseline passes read the item
indices and margins separately. Positioning changes each fragment in
place. The board avoids three transfers of 1,000 fragments on every
layout, even though 950 of those fragments already came from retained
layout results.

This helps large grids regardless of their track sizing functions.
Subgrids still need their parent's final baseline groups before layout,
so a grid containing subgrids merges them into a second vector in grid
item order. Other formatting contexts are unchanged.

### Measurements

The separate release builds had very different loads. Even board
recording and typing, whose code was unchanged, took about twice as
long in the second series. These are the five-process results, with
the same procedure as the previous steps.

| Case | Before | In grid order |
| --- | ---: | ---: |
| Board, CPU ms | 11.068 [10.417, 12.370] | 20.833 [18.880, 20.833] |
| Board layout, elapsed ms | 3.671 [3.603, 3.988] | 5.537 [5.479, 6.006] |
| Board recording, elapsed ms | 6.657 [6.439, 7.846] | 14.755 [14.180, 15.393] |
| List, CPU ms | 1.116 [1.004, 1.451] | 2.567 [2.232, 2.790] |
| Page step, CPU ms | 0.977 [0.488, 0.977] | 2.930 [2.441, 3.418] |
| Page first bitmap, elapsed ms | 421.677 [404.723, 440.117] | 913.840 [833.083, 963.790] |
| Page working set, MB | 159.0 [158.6, 159.2] | 158.7 [158.6, 159.1] |
| Typing, CPU ms | 0.234 [0.156, 0.234] | 0.391 [0.391, 0.469] |
| Empty callback, elapsed ms | 0.000 [0, 0] | 0.001 [0.001, 0.001] |

To compare under similar load I built both versions of the three
changed grid functions in one release binary. A temporary switch at
grid layout entry selected the functions from `d47df9ba7` or the new
ones. I ran five pairs of fresh processes with the same test and both
dumps off, starting with the older version in odd pairs. The slowest
new layout median beat the fastest old one. Median board layout time
fell by 30% and board CPU by 5%. The ranges for total CPU overlap.
The other cases do not exercise this grid change.

| Paired runs | Before | In grid order |
| --- | ---: | ---: |
| Board, CPU ms | 12.370 [11.068, 16.276] | 11.719 [9.766, 13.672] |
| Board layout, elapsed ms | 4.190 [3.909, 5.224] | 2.925 [2.519, 3.349] |
| Board recording, elapsed ms | 7.751 [6.995, 9.727] | 7.836 [6.602, 9.380] |
| List, CPU ms | 1.228 [1.116, 1.674] | 1.339 [1.116, 1.674] |
| Page step, CPU ms | 1.465 [0.977, 1.465] | 0.977 [0.977, 1.953] |
| Page first bitmap, elapsed ms | 465.830 [448.601, 634.897] | 559.784 [434.597, 616.078] |
| Page working set, MB | 159.0 [158.6, 159.0] | 159.0 [158.6, 159.3] |
| Typing, CPU ms | 0.234 [0.234, 0.312] | 0.234 [0.234, 0.312] |

### Verification of grid item assembly

All 930 pictures and 930 files of client rectangles matched byte for
byte. So did all 238,935,875 bytes of computed styles. The new unit
test covers every subset of five items deferred to the second pass,
in a grid order different from source order. It checks the baseline
inputs, which items were laid out late, the final order and preservation
of the vector allocation when no items were deferred.
Windows release and Linux debug at `280085e15` each passed 13 unit
and 83 integration tests. The Linux commands omit `--release`.
No demos changed. Full suites, census and coverage were not run.

```sh
cargo test --locked --release -p div-layout --lib grid:: -- \
  retained_tests::a_change_lays_out_only_the_boxes_around_it \
  retained_tests::changed_pages_lay_out_like_new_ones \
  retained_tests::more_changed_pages_lay_out_like_new_ones
cargo test --locked --release --no-fail-fast -p div-layout -p div-engine -p divui \
  --features divui/testing --test grid_area_name_tests \
  --test grid_auto_placement_cursor_tests --test grid_auto_track_max_tests \
  --test grid_reversed_lines_tests --test grid_text_run_tests \
  --test sp13_e_baseline_tests --test sp13_f_fragmentation_tests \
  --test fragmented_grid_positioned_ownership --test grid_z_order_hit_testing \
  --test grid_layout_oracle --test grid_tracks_oracle --test grid_text_run \
  --test item_paint_order_oracle
```

## Delivering accessibility updates

Set `DIV_FRAME_ACCESSIBILITY=1` for the same release test, on both
revisions. Use the test files from this step with the previous engine
at `280085e15`. This requests the initial AccessKit tree after the first
bitmap and a delta after each frame. The frame CPU times now include
the update and dropping the preceding delta within each batch. The
benchmark reports delivery time separately and counts the nodes sent.
It excludes processing by a native screen reader. The bitmap and
working set measurements precede the first accessibility request.

This is a different workload from scrolling with no active adapter.
A 12 px scroll changes 28,001 of 28,004 nodes because their bounds are
in viewport coordinates. The unchanged board cells stay out of the
delta, but the engine builds their nodes and checks them every time.
A temporary timer in the old engine gave these median elapsed times
for the page, in separate runs for construction and delivery.

| Operation | ms |
| --- | ---: |
| Build hit geometry | 6.819 |
| Collect semantics and owners | 3.610 and 0.323 |
| Prepare static text runs | 22.684 |
| Build and insert nodes, including 12.905 ms on element properties | 32.329 |
| Join text runs | 4.593 |
| Filter relations and number sets | 4.325 and 0.541 |
| Compare trees and copy changed nodes | 18.683 |
| Sort copies | 4.261 |
| Replace the previous tree | 6.174 |

The two most expensive passes over nodes used hash tables with
128-byte values, in a different order in each tree. Now
`crates/div-engine/src/accessibility_nodes.rs` keeps a vector in
insertion order and indexes it by ID. The comparison visits each
vector in order when the IDs match, falling back to the index wherever
the tree changed order. It sorts references to the changes before
copying them. The index also serves relation lookups, focus and
individual node queries. A complete snapshot still sorts by ID.

### Measurements with accessibility active

| Case | Before | In traversal order |
| --- | ---: | ---: |
| First page tree, elapsed ms | 99.368 [95.382, 104.404] | 90.375 [86.665, 116.474] |
| Page tree per scroll, elapsed ms | 106.755 [104.622, 126.754] | 98.341 [94.510, 106.348] |
| Page step, CPU ms | 106.445 [102.539, 125.488] | 99.609 [95.215, 104.980] |
| Board, CPU ms | 16.276 [14.974, 17.578] | 17.578 [16.927, 24.740] |
| List, CPU ms | 2.232 [2.121, 2.232] | 2.679 [2.455, 3.906] |
| Typing, CPU ms | 0.312 [0.312, 0.391] | 0.391 [0.312, 0.469] |
| Empty callback, elapsed ms | 0.001 [0.001, 0.001] | 0.001 [0.001, 0.001] |

The smaller workloads were slower in the second series. To check the
effect of concurrent builds I also ran five pairs of processes with
both implementations in one temporary release binary, alternating the
starting version. The control used the old map, capacity estimate,
comparison and sort. Neither version wrote dumps during the pairs.

| Paired runs | Before | In traversal order |
| --- | ---: | ---: |
| First page tree, elapsed ms | 112.358 [94.311, 125.271] | 103.740 [89.875, 107.399] |
| Page tree per scroll, elapsed ms | 126.287 [113.043, 149.965] | 98.797 [97.044, 108.307] |
| Page step, CPU ms | 125.488 [113.281, 151.855] | 99.121 [96.191, 108.887] |
| Board, CPU ms | 19.531 [16.276, 21.484] | 18.880 [16.927, 19.531] |
| List, CPU ms | 3.013 [2.455, 3.237] | 2.567 [2.455, 3.013] |
| Typing, CPU ms | 0.391 [0.391, 0.391] | 0.391 [0.312, 0.391] |
| Empty callback, elapsed ms | 0.001 [0.001, 0.001] | 0.001 [0.001, 0.001] |

Large trees with stable order and widespread changes benefit most.
Page step CPU fell 6% in the separate builds and 21% in the paired
runs. The ranges overlap for the smaller cases in the pairs. The
comparison still visits every node, so sending only 100 changed nodes
per board step is expensive. Without a tree request the new code
does no work.

To make scrolling cheap with a screen reader, the tree would need
coordinates relative to scroll containers and a way to update their
transforms alone. That needs adapter tests for nested scrollers,
fixed and sticky boxes, transformed text runs, hit testing and
clipping. Keeping the existing absolute bounds requires sending almost
the entire page. A separate invalidation path for changed names,
relations, text runs and geometry could avoid rebuilding unchanged
parts on the board.

### Verification of accessibility updates

With `DIV_FRAME_DUMP` the benchmark also saves the initial update and
the last update of each batch in debug format. All 30 files matched
byte for byte, as did all 930 pictures, 930 client rectangle files
and 238,935,875 bytes of computed styles. The unit test moves nodes,
removes a node, changes values, overwrites a duplicate and reuses a
slot with a new generation. No demos changed.

Windows release passed 20 unit tests, 158 engine and UI integration
tests, 16 component tests and the Windows UI Automation test. The
separate screen reader scaling measurement also passed, taking
3.1635 ms for 100 rows and 13.5365 ms for 400. Linux debug at
`15f6e7ab6` passed the first three commands without `--release`
(20, 158 and 16 tests). The scaling measurement was ignored there.
Full suites, census and coverage were not run.

```sh
cargo test --locked --release -p div-engine --lib accessibility -- aria:: \
  accessible_name:: text_runs:: static_text_runs:: announcements::
cargo test --locked --release --no-fail-fast -p div-engine -p divui --features \
  divui/testing --test accessibility_pages --test accessibility_scroll_ownership \
  --test dialog_accessibility_oracle --test foreign_elements \
  --test accessibility_screen_reader --test accessibility_tree_oracle \
  --test app_resilience --test canvas_fallback --test field_menu \
  --test list_rows --test native_disabled_groups --test nesting_depth \
  --test reading_text --test v02_conformance
cargo test --locked --release --no-fail-fast -p div-components \
  --test accessibility_tree --test semantic_components \
  --test disclosure_controls
cargo test --locked --release -p divui --features windows,testing \
  --test windows_accessibility
cargo test --locked --release -p div-engine -p divui --features divui/testing \
  --test accessibility_screen_reader \
  a_page_four_times_as_long_takes_about_four_times_as_long -- --ignored \
  --nocapture
```

## Reserving space for flex items

The release scene test at `15f6e7ab6` gave a median working set of
159.1 MB after the first page bitmap. In a separate diagnostic run
I counted the net bytes requested from the Rust system allocator by
allocation size. Of 134,276,202 live bytes, 56,451,024 were in
allocations the size of one, two or four fragments. That count alone
cannot tell which parts of layout own the bytes.

A walk of the layout tree, then the retained layouts, counted every
nonempty child allocation once by address. There were 40,004 such
lists. At 1,008 bytes per fragment their capacity took 58,468,032
bytes, of which 8,001 slots were spare. Two thousand lists held one
fragment in four slots, another two thousand held three in four.
The retained layout cache also kept 22,003 results in 12,003 boxes,
with no unused result slots. Those results occupy a further 25.2 MB
at 1,144 bytes each. The diagnostic counters were removed before timing.

`crates/div-layout/src/flex/item_fragments.rs` now reserves one slot
per non-collapsed flex item before positioning the lines. That includes
anonymous text items. Out-of-flow boxes are still handled separately.
Small rows and columns gain most. A container that already filled its
allocation saves no space, and counting the items takes an extra pass
over their collapse flags. Other formatting contexts are unchanged.

The same allocator probe after the change counted 126,212,202 live
bytes on the page, a reduction of exactly 8,000 fragment slots. The
board saved 3,000 slots, dropping from 23,520,295 to 20,496,295 bytes.
These counts exclude allocations made outside the Rust allocator and
differ from the process working set.

### Measurements

Five fresh release processes as above with accessibility off. Memory
fell 5.4% for the page and 5.9% for the board. The timing ranges overlap.

| Case | Before | With reservation |
| --- | ---: | ---: |
| Page working set, MB | 159.1 [158.4, 159.2] | 150.5 [149.5, 150.9] |
| Board working set, MB | 49.0 [48.7, 49.3] | 46.1 [45.8, 46.4] |
| Page first bitmap, elapsed ms | 440.248 [433.945, 461.405] | 438.724 [406.596, 449.258] |
| Page first bitmap, CPU ms | 437.500 [421.875, 468.750] | 421.875 [406.250, 437.500] |
| Page initial layout, elapsed ms | 200.182 [195.501, 206.541] | 189.848 [183.475, 199.155] |
| Page step, CPU ms | 0.977 [0.977, 0.977] | 0.977 [0.488, 0.977] |
| Board, CPU ms | 10.417 [9.115, 10.417] | 9.766 [9.766, 10.417] |
| List, CPU ms | 1.116 [1.116, 1.228] | 1.004 [1.004, 1.116] |
| Typing, CPU ms | 0.234 [0.234, 0.234] | 0.156 [0.156, 0.234] |
| Empty callback, elapsed ms | 0.000 [0, 0] | 0.000 [0, 0.001] |

The page remains above the 108.5 MB goal. Trimming the last spare
slot would save only 1,008 bytes. A larger reduction needs a change
to the representation of fragments. Move rarely used data for table
decoration, fragmentation and positioned boxes out of the common
record, and share immutable parts of that record across retained
measurements and final layout. Keep offsets and other parent-specific
placement data separate. Check copy-on-write behavior when the parent
changes a child's geometry and compare retained layouts with full
layouts, including columns and tables. This affects public fragment
fields and needs coordination with their readers.

### Verification of flex storage

All 930 pictures, 930 files of client rectangles and 238,935,875 bytes
of computed styles matched byte for byte. The new test grows a wrapping
row with collapsed and visible items and checks the capacity and order
of its children. Windows release passed 82 unit tests and 482
integration tests. Linux debug at `90c1a1916` passed 82 and 483
with the same commands without `--release`, including the Linux-only
fractional baseline test.
No demos changed. Full suites, census and coverage were not run.

```sh
cargo test --locked --release -p div-layout --lib flex:: -- \
  retained_tests::a_change_lays_out_only_the_boxes_around_it \
  retained_tests::changed_pages_lay_out_like_new_ones \
  retained_tests::more_changed_pages_lay_out_like_new_ones
cargo test --locked --release --no-fail-fast -p div-layout -p div-engine -p \
  divui --features divui/testing --test flex_alignment \
  --test flex_direction_wrap --test flex_edge_cases --test flex_fixes_validation \
  --test flex_grow_shrink --test flex_text_run_tests --test flex_wpt_spec \
  --test sp13_e_baseline_tests --test sp17_auto_height_flex_basis_tests \
  --test sp17_flex_abspos_safe_alignment_tests \
  --test sp17_flex_abspos_static_edge_tests --test flex_percentage_axes \
  --test button_baseline --test fractional_baseline \
  --test item_paint_order_oracle
```

## Empty animation frame callbacks

The original window path called the compositor and returned a frame
for every callback, including when the compositor had no work.
The initial headless measurement did not include this path. The
window benchmark now counts frames returned for presentation.
It uses `PlatformApplication` on an already drawn window document
with a text label. It requests one callback per tick and delivers
`Presented` for each frame returned.

Run the release measurement below in five fresh processes. For the
baseline at `90c1a1916`, use the same `empty_callback_cost` benchmark
with `tick` calling `Some(app.render(time).unwrap())` and expect one
frame per callback. In each process take the median time per callback
over five batches of 500, then take the median and range across the
five processes. With `DIV_FRAME_DUMP`, the separate picture test writes
the displayed bytes after each of eight updates.

| Window application | Before | Separate callback ticks |
| --- | ---: | ---: |
| Callbacks per run | 2,500 | 2,500 |
| Frames returned after startup | 2,500 | 0 |
| Elapsed microseconds per callback | 0.528 [0.518, 1.074] | 0.365 [0.363, 0.409] |

This measures the application through the handoff to the presenter.
It excludes event loop overhead and actual presentation. A separate
attempt to measure a native software window stopped at creation of
the private test desktop with access denied. Native presentation
timing and event delivery on a live display remain unverified.

### Scheduling

A native repaint can also be a request to restore lost window
contents. The desktop runtime schedules a separate event for callbacks
when it has a successful frame, no pending repaint and no visual
change. It coalesces these events per window and uses the existing
frame rounds and pacing. A native repaint takes precedence and
invalidates the queued event. First draws, resize and recovery still
go through the normal window path.

The callback path runs the same document frame steps. The app checks
the last scene generation, visual changes, focus, accessibility,
drag state and popup state again after the callbacks. When nothing
changed, it returns no frame and the runtime skips the compositor
handoff, presentation and `Presented` event. The callback can still
queue its successor. A callback that changes the page draws in the
same tick. Applications implementing only the existing platform trait
methods continue to receive native repaint requests.

### Verification of callbacks

All eight 1,000 by 800 buffers matched the previous build byte for
byte across empty callbacks, text edits and a style change. The
picture test also compares each buffer against a forced render.
Tests cover a callback scheduling its successor, repaint priority,
coalescing, resizing and accessibility changes.

The separate headless comparison matched 930 pictures, 930 client
rectangle files and 238,935,875 bytes of computed styles exactly.
These frames do not go through desktop scheduling. They show the
remaining costs with the same release procedure as before.

| Case | Before | After |
| --- | ---: | ---: |
| Page first bitmap, elapsed ms | 434.812 [426.787, 445.058] | 433.372 [402.372, 439.686] |
| Page working set, MB | 150.3 [150.0, 150.4] | 150.4 [150.1, 150.7] |
| Page step, CPU ms | 0.977 [0.977, 0.977] | 0.977 [0.977, 0.977] |
| Board, CPU ms | 9.766 [9.766, 10.417] | 9.766 [9.766, 10.417] |
| List, CPU ms | 1.116 [1.116, 1.228] | 1.116 [1.004, 1.228] |
| Typing, CPU ms | 0.234 [0.156, 0.234] | 0.234 [0.156, 0.234] |

Windows release passed 25 platform and 32 UI unit tests, plus 64
integration tests. The ignored measurement passed separately in
each of the five runs. Linux debug at `fd6d39774` passed the same
25, 32 and 64 tests using `linux` in place of `windows` and omitting
`--release`. The timing test was ignored on Linux. The separate
`no_display` check passed. Both `multi_window` and `wake` reported
skips without an X11 display. No demos changed. Full suites, census
and coverage were not run.

```sh
cargo test --locked --release -p divui --features windows,testing \
  --test animation_frame_cost -- --include-ignored --nocapture \
  --test-threads=1
cargo test --locked --release -p div-platform --features windows --lib \
  callback_frame:: -- desktop::tests:: window_recovery:: frame_pacing:: \
  damage::
cargo test --locked --release -p divui --features windows,testing --lib \
  app::tests:: -- app_spec:: animation_frame::
cargo test --locked --release --no-fail-fast -p divui \
  --features windows,testing --test animation_frame_cost \
  --test animation_frames --test native_animation_clock \
  --test native_animation_easing --test present_damage --test scrolled_frames \
  --test native_popups_draw --test native_popup_windows \
  --test window_events_oracle --test window_focus --test resize_observer \
  --test intersection_observer --test app_resilience
cargo test --locked --no-fail-fast -p div-platform --features linux \
  --test multi_window --test wake --test no_display
```

## Sources

Original work. The test shares Div's row benchmark and styled-page
fixtures and uses the workspace's existing Windows bindings for timing
and memory. The painting change follows the phase ordering in CSS 2.2
Appendix E and the existing Div stacking and decoration rules. The grid
change uses CSS Grid Layout Level 2 section 12 and Div's sizing rules.
The font checks follow Div's existing decoration and placement code.
The accessibility change uses Div's existing AccessKit update format.
The flex storage change follows Div's existing rules for emitting items.
The callback scheduling change uses Div's frame rounds, scene generations
and existing window repaint checks.
