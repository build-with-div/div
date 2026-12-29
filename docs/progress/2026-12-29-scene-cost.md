# Frame costs outside raster, 29 December 2026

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
A window can still present the unchanged scene.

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
Windows release passed 62 engine tests and 89 integration tests. The
caret reveal test runs on Linux only. Full suites, census and coverage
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

## Sources

Original work. The test shares Div's row benchmark and styled-page
fixtures and uses the workspace's existing Windows bindings for timing
and memory.
