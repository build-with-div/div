# GPU drawing, 29 December 2026

## Offscreen replay

Div will use Vulkan 1.1 on Windows and Linux. Both platforms can use the same
Ganesh backend and load the driver at run time. Windows resolves the loader
in the system directory. The existing OpenGL presenter and the processor
path remain available. The first offscreen step left window selection unchanged.

- `div-paint/src/gpu_replay.rs` draws the ordinary document recording at
  its recorded scale, then applies viewport controls and the same fractional
  scanline policy as the processor. It bounds damage with one rectangle,
  expands it across clip-dependent edges and repaints the whole document
  for clip-sensitive layers or filtered backdrops.
- `div-compositor/src/gpu.rs` retains the document surface, fills each
  acquired buffer and discards the retained state on failed presentation.
  The backend owns acquisition, resize, submission and teardown.
- `div-compositor/src/gpu/vulkan.rs` uses a runtime loader and the allocator
  in Skia's Vulkan build. The offscreen diagnostic permits a software device
  and reads back only its own render target. The 64 MiB resource cache limit
  and the threshold for distance-field text are provisional.

## Verification

Windows, default features, at `9ab91a7f`, with `--locked`:

- `check -p div-compositor` passed.
- `test -p div-compositor --lib` passed 13 tests. The device tests use raster
  surfaces, including a back buffer cleared to an unrelated color on every
  acquisition, simulated failure, scale changes and local damage.
- `test -p div-paint --lib -- render::tests:: damage::tests::` ran together
  with the compositor tests. 14 passed and one Linux glyph test was ignored.
- `test -p div-paint --test clip_edge_aa` passed.

The Linux command for the first Vulkan comparison is
`DIV_TEST_VULKAN_DEVICE=llvmpipe cargo test --locked -p div-compositor --features vulkan-comparison --lib gpu:: -- --nocapture`.
It compares ten pictures at scales 1 and 1.5, reports every changed pixel
count and maximum channel difference, and requires exact solid rectangles
and repeat frames. This is a diagnostic against processor rendering.
Chrome, census and coverage results are unmeasured.

At `9ab91a7f` the Linux build completed. Five compositor tests passed,
then Ganesh rejected llvmpipe (LLVM 21.1.8) during context creation.
No Vulkan picture was drawn. The paint tests did not run.

The pinned Skia build includes Vulkan Memory Allocator when building for
Vulkan. Ganesh creates an allocator for callers that supply none only with
`SK_USE_VMA` defined. The Rust bindings supply none. The workspace, CI,
developer commands and generated app profiles now set the define.
The merged archive list and generated profiles request Vulkan. The
temporary migration for older generated profiles was removed before release.
An app with custom Skia flags needs to add `-DSK_USE_VMA` when it builds
Skia. An existing Vulkan archive without the flag needs rebuilding.

Checked the 12 updated flag lists against their previous values and verified
that all previous flags remain. There was no matching Windows
archive, so `test --locked -p div-cli --bin div skia::` did not start.
At `9fa4307b` Linux passed all 11 CLI Skia tests and the following run passed
6 compositor and 15 paint tests on llvmpipe (LLVM 21.1.8, 256 bits).

```sh
DIV_TEST_VULKAN_DEVICE=llvmpipe cargo test --locked --no-fail-fast -p div-compositor -p div-paint --features div-compositor/vulkan-comparison --lib -- gpu:: render::tests:: damage::tests:: --nocapture
```

Five of ten first frames were exact. All repeats were stable. The red and
blue boxes matched at both scales. Controls also matched at scale 1.
The remaining frames differed as follows, in premultiplied sRGB bytes.

| Sample | Scale | Changed / total pixels | Maximum absolute RGBA differences | Sum of absolute differences |
| --- | --- | --- | --- | --- |
| Rounded | 1 | 70 / 90,600 | 42, 42, 0, 0 | 2,420 |
| Text | 1 | 2,275 / 90,600 | 4, 6, 4, 0 | 12,559 |
| Rounded | 1.5 | 121 / 204,300 | 78, 78, 0, 0 | 5,572 |
| Text | 1.5 | 1,835 / 204,300 | 4, 6, 4, 0 | 10,100 |
| Controls | 1.5 | 218 / 204,300 | 113, 113, 113, 0 | 6,252 |

These are offscreen results for a software Vulkan implementation. The
first difference in the control recording was at (877, 0). The largest
was on the arrow. The follow-up below used the same software driver.

## Window presentation

`div-compositor/src/gpu/vulkan/window.rs` creates Win32, Xlib or XCB
surfaces and tests presentation support for each window. When several adapters
can present, Div checks their surface formats and image usage before
creating a device. On Windows it matches the current monitor's active
display source to Vulkan's device LUID. The default order favors that
adapter, then integrated graphics. High performance favors discrete
graphics first. Crossing monitors on Windows requests a redraw and
repeats selection before rebuilding the swapchain, even if the size
and scale stay the same. Compatible windows
on a UI thread share the Vulkan instance, logical device, graphics queue
and Ganesh context. A lost device is retired for all its windows.

`window/swapchain.rs` wraps each swapchain image in a Ganesh surface.
FIFO presentation waits for a free image with a fence and signals a
separate semaphore per image for presentation. No window pixels go back
to the processor. A zero extent suspends rendering and a stale extent
requests a new frame. A suboptimal presentation schedules a rebuild on
the next draw. The previous chain is released before creating a new one.

The same Linux command now includes a test using only
`VK_EXT_headless_surface`. It exercises two swapchains, resize, scale
changes, pixel checks on a private headless image, interrupted painting,
shared device loss simulation and shutdown. At `6e5c3b3d` the Linux run
passed 10 compositor tests and 15 paint tests. The ten offscreen comparisons
gave the same results as above. A separate
`cargo test --locked -p div-compositor --features vulkan --lib` passed 15 tests.

## Desktop handoff

The Linux and Windows features of `divui` enable the Vulkan presenter in
`div-platform` on those targets. The platform owns the window and device.
The initial implementation used softbuffer and tried Vulkan synchronously
on the next redraw. The [startup policy](#startup-and-handoff) below replaces
that timing. The first successful Vulkan presentation releases the software
frame cache and presenter. A failed attempt reuses the same recording on
the processor and forces full damage. Repeated stale acquisitions at a
single viewport fall back after two retries. A new size or scale gets a
fresh retry allowance. The CPU path still owns headless rendering.

The Rust backend preference and `DIV_RENDERER` setting are described in
the rendering guide. The C event uses the existing auto value for Vulkan.
Windows checks the remote session metric. Linux treats SSH and nonlocal
X11 display names as remote. Adapter type and name checks exclude known
software and virtual devices. These checks do not identify all virtual
machines. A missing display identifier leaves the hardware ranking in effect.

In-window popup bitmaps and shadows draw over the acquired image. Separate
native popup windows keep their CPU presenter. The desktop handoff tests
use callbacks in place of a visible window. At `d7cd271b` the Linux runner
passed the llvmpipe and paint tests above, the following desktop tests
and the FFI check.

```sh
cargo test --locked --no-fail-fast -p divui -p div-platform --features divui/linux,divui/async --lib -- window_drawing:: app::tests:: app_spec::desktop::tests:: desktop::tests:: window_recovery:: frame_pacing::
cargo test --locked -p divui --features linux,async --test native_raster_options
cargo check --locked -p div-ffi --features linux
```

Each window now has one chance to replace a lost device. The presenter
drops the old swapchain before trying the same recording again. A second
loss, failed recreation or ordinary initialization error selects processor
drawing for the rest of the window's lifetime.

At `81bdcf954` the Linux Vulkan comparison build passed all 23 compositor
tests, including adapter ranking, surface requirements and a simulated
change of monitor at the same size and scale on a headless swapchain.
The desktop filters above passed 18 platform and 35 app tests. All three
picture tests under `compare_vulkan_` passed, including exact checks for
the exclusion mask and pixelated image. The Windows processor build
passed all 17 compositor tests, including monitor name and LUID handling.
Actual movement across adapters remains untested.

## Control edges

The 15 logical pixel scrollbar in the controls sample starts at physical
x = 877.5 at scale 1.5. The track and arrow use aliased fills. Their
gray levels are 252 and 139, a separation of exactly 113. The diagnostic
now prints the neighborhood of the largest difference with and without
the repair, including the CPU and Vulkan channel values. For fractional
scale, the window path draws just the narrow scrollbar strips with the
processor's fill rule and composites them on the device. No document
pixels come back.

At `1f94898f` Linux passed all 12 compositor and 15 paint tests, including
shared device loss and replacement, and 18 platform and 35 app tests.
All four offscreen demos ran on llvmpipe. Six of the ten pictures matched
the processor exactly, including both control pictures. The tests now
require exact control pixels on top of the existing solid and repeat checks.

The 9 by 7 crop of the unadjusted arrow at x = 878 through 886 and
y = 13 through 19 shows a dark gray triangle on an almost white track.
Rows 13 through 15 agree as the triangle widens by one pixel per row.
On row 16 the processor continues the triangle from x = 882, while Vulkan
shows only the track. Rows 17 through 19 are all track on both. The
113-level peak is a missing row of solid arrow pixels, not antialiasing.
Of the 218 different pixels, 205 were in column 877 along the track.
After the repair the whole 900 by 227 picture matches.

The rounded blue box has the same recorded path and transform on both
devices. The remaining peak at scale 1.5 is a coverage difference on
the upper left arc. In the crop x = 6 through 14, y = 2 through 8 the
white background gives way to blue along the same curve. In row 5 the
red and green channels at x = 10 are 224 on the processor and 146 on
Vulkan. At x = 11 they are 46 and 39. Both are solid blue from x = 12.
There are no solid white to solid blue flips in either picture. The
peak at scale 1 is 42 at (11, 1). The last row at scale 1.5 repeats the
top row because of the fractional scanline rule. The text peaks remain
4, 6, 4 in RGB with identical alpha.

On Windows the raster replay checks at 1.25, 1.5 and 1.75 passed in
`cargo test --locked -p div-compositor --lib` (15 passed). The paint
render and damage filters passed 14 with one existing ignored test.
`cargo test --locked -p div-paint --test clip_edge_aa` passed.

## Wider picture diagnostics

These opt-in tests replay the same recording with each renderer. They
never use browser pictures or change the Chrome comparison path. Counts
and absolute sums include every byte difference. For investigation the
report also counts pixels with a channel more than 16 levels outside
the other picture's local 3 by 3 range, checking both directions. This
helps locate differences in flat interiors. It is not a pass threshold.

- `cargo test --locked -p pixel-compare --features vulkan-comparison --bin pixel_compare -- compare_vulkan_pages --nocapture`
  samples 384 pages at 800 by 600 logical pixels at scales 1 and 1.5.
  It takes the SP and pending examples, up to six additional cases per
  paint keyword, then evenly spaced entries in the remaining sorted list.
- `cargo test --locked -p divui --features drawing-bench-vulkan --lib -- compare_vulkan_effects --nocapture`
  covers the 161 trees in Div's everyday CSS paint cases at both scales.
- `DIV_COMPARE_PICTURES=1 cargo test --locked -p divui -p motion -p canvas-board --features drawing-bench,divui/drawing-bench-vulkan --test drawing_bench --bins -- drawing_bench picture_media --nocapture --test-threads=1`
  compares frames 0, 1, 8 and 32 of each demo and a media scene with PNG,
  SVG and changing video frames. Repeat with `DIV_COMPARE_PICTURES=1.5`.
  Each sampled frame also compares the retained result against a fresh
  Vulkan replay to isolate damage errors.

### Linux software Vulkan results at `ca8b24eae`

All 20 compositor tests passed on llvmpipe (LLVM 21.1.8). Each of the
40 sampled demo and media frames matched its fresh Vulkan replay exactly.
The following totals compare the four frames per scene to the processor.
Mean error is the absolute RGB difference per channel over all pixels,
including exact ones. Alpha matched throughout. No sample exceeded the
other picture's local range by more than 16 levels.

| Scene | Scale | Changed / total | Mean error | Peak |
| --- | --- | --- | --- | --- |
| List | 1 | 66,845 / 3,200,000 | 0.0195 | 33 |
| Board | 1 | 358,880 / 3,200,000 | 0.3979 | 29 |
| Canvas | 1 | 8,876 / 3,840,000 | 0.0102 | 63 |
| Motion | 1 | 37,623 / 1,740,800 | 0.0222 | 32 |
| Media | 1 | 52,882 / 256,000 | 0.2080 | 63 |
| List | 1.5 | 111,681 / 7,200,000 | 0.0283 | 70 |
| Board | 1.5 | 570,470 / 7,200,000 | 0.2784 | 43 |
| Canvas | 1.5 | 14,204 / 8,640,000 | 0.0050 | 40 |
| Motion | 1.5 | 61,088 / 3,916,800 | 0.0198 | 52 |
| Media | 1.5 | 100,584 / 576,000 | 0.1482 | 63 |

For the 161 CSS cases, 48 were exact at scale 1 and 41 at scale 1.5.
Across their full frames 227,418 and 503,141 pixels differed, respectively.
The peak differences were 83 and 255. Four pixels per scale were more
than 16 levels outside the other image's local range, around a rounded
backdrop blur, an outline with a border and, at 1.5, a 3D transform.
The 384-page sample was not run. Compiling it can take 19 GB of memory.

At scale 1.5 three cases had peaks above 100. The exclusion mask switched
284 pixels between green and white. In the pixelated background 150 pixels
differed, including a blue to yellow change at (105, 75). The hue wheel
had a 131-level blue difference at (82, 75) beside the sweep center.
The follow-up records those sampling locations and replays narrow strips
at rectangular exclusion boundaries and sparse texel ties, and a 3 by 3
area at an ambiguous gradient center. These use the processor's sampling
rules under the current damage clip. Pictures with clip-sensitive layers
or filtered backdrops keep native GPU sampling.

### Linux software Vulkan results at `df24d619f`

The llvmpipe rerun passed 12 compositor, 18 paint and three app comparison
tests, plus five demo tests at each of two scales (43 tests in total).
All 40 sampled frames again matched fresh Vulkan replays. The exclusion
mask and pixelated background matched processor output exactly at both
scales. The hue wheel peak at scale 1.5 fell from 131 to 54.

| Scale | Exact CSS cases | Changed pixels | Absolute sum | Peak | Outside local range by over 16 |
| --- | --- | --- | --- | --- | --- |
| 1 | 48 / 161 | 227,418 | 648,950 | 83 | 4 |
| 1.5 | 43 / 161 | 502,700 | 1,230,934 | 81 | 4 |

The follow-up command
`cargo test --locked -p divui --features drawing-bench-vulkan --lib -- compare_vulkan_ --nocapture`
also checks scrollbar pixels on engine recordings and measures the
document replay area when an input caret blinks in a 1920 by 1080
viewport. The scrollbar pictures matched at scales 1, 1.25, 1.5 and
1.75. Hiding and showing the caret each repainted 60 of 2,073,600
document pixels. An unchanged recording repainted zero. Presentation
still copies the retained image into each acquired buffer.

For moving samples at frames 1, 8 and 32, list and media repainted the
whole viewport. Canvas repainted 900,000 of 960,000 pixels at scale 1
and 2,023,200 of 2,160,000 at 1.5. Board repainted 731,696 to 738,464
of 800,000 and 1,639,456 to 1,655,220 of 1,800,000 respectively. Motion
ranged from 57,216 to 397,374 of 435,200 and 125,772 to 883,404 of
979,200. A single damage rectangle can include much of the viewport
when distant elements change together.

### Live style changes

The additional `divui` diagnostic applies 399 values of 26 CSS properties
to one live document at each scale. A translucent card with two sizes of
text overlaps two background colors. The inputs come from Div's
`everyday-css-v1/cases.json`, omitting URL references. They include
invalid declarations and equivalent spellings. On Windows the processor
test passed with 260 distinct picture fingerprints at scale 1 and 259
at 1.5. These are variants of one layout, separate from the 161 paint
trees and the unrun 384-page sample.

The Vulkan comparison measures each full redraw against processor pixels
and requires the retained result after each change to match the full
Vulkan redraw byte for byte. Reports use the property name and zero-based
index in the input array.

```sh
cargo test --locked -p divui --features drawing-bench --lib -- style_changes_produce_distinct_recordings --nocapture
DIV_TEST_VULKAN_DEVICE=llvmpipe cargo test --locked -p divui --features drawing-bench-vulkan --lib -- compare_vulkan_style_changes --nocapture
```

At `867a71520` llvmpipe failed the retained comparison. All 398 changes
at scale 1 matched, but 18 of 398 at scale 1.5 differed. Two used opacity
and 16 used blending. Across the 18 frames, 203 pixels differed by up to
six levels per channel. The peaks were on the rounded card and icon.
GPU replay now marks clip-dependent edges drawn inside layers, including
those from nested pictures. Damage that reaches such an edge expands
up and left to keep the same layer origin as a full draw. A caret inside
the solid region can still use a small clip.

The independent full draws at that revision gave the following results
against the processor.

| Scale | Exact inputs | Changed pixels | Absolute sum | Peak | Outside local range by over 16 |
| --- | --- | --- | --- | --- | --- |
| 1 | 1 / 399 | 849,269 | 4,680,610 | 234 | 126 |
| 1.5 | 1 / 399 | 1,648,281 | 7,050,243 | 219 | 150 |

Both peaks came from `border-top-left-radius` values 23 and 24, which
compute an infinite radius. After normalization only one corner remained
rounded. The painter clips the four sides individually when the inner
radii no longer fit. At scale 1 the square upper right join at (302, 59)
was dark blue on the processor and almost white on Vulkan. GPU replay
now resolves the square joins of these split borders using the existing
processor sampling path. The perspective rotation in `transform[13]`
also showed a 194-level peak, investigated below. The diagnostic
now prints crops for jumps of 128 levels or more.

At `2700be017` llvmpipe passed all 49 selected tests. All 796 style
transitions and 40 sampled demo and media frames matched fresh Vulkan
redraws exactly. The two border cases now peak at 37 at scale 1 and 60
at scale 1.5. The 161 paint cases and the caret replay areas were unchanged.

| Scale | Exact inputs | Changed pixels | Absolute sum | Peak | Outside local range by over 16 |
| --- | --- | --- | --- | --- | --- |
| 1 | 1 / 399 | 849,265 | 4,678,156 | 194 | 124 |
| 1.5 | 1 / 399 | 1,648,279 | 7,049,091 | 194 | 150 |

### Text under perspective

The remaining peaks in the style comparison are inside the second line
of text after `perspective(100px) rotateY(45deg)`. At scale 1 the crop
from x = 48 to 56 shows a dark horizontal stroke on a pale background.
At x = 52 on row 98 the processor has already returned to the background
(red 212), while Vulkan still shows the stroke (red 18). At scale 1.5 the
crop from x = 76 to 84 shows the other edge of the stroke. At (80, 145)
the processor has begun the stroke and Vulkan still shows the background.
Both show the solid stroke on row 147.

The follow-up projects the ink bounds of individual glyphs during
recording. For a small projected run, replay uses the processor's
coverage in that region with the same tile origin and stacking order.
It uploads the cropped region without reading the display or GPU surface.
The total area is limited to 262,144 pixels per recording, decided before
damage clipping. Runs crossing the camera plane, filtered backdrops,
clip-sensitive recordings and large untiled surfaces keep native Ganesh
sampling. This covers horizontal shaped text whose perspective is
already known when painting the run. An outer transform applied later
to a nested picture can still produce different glyph edges.

`compare_vulkan_projected_text` checks isolated labels rotated by 45
and −30 degrees at both scales. Its first version required exact processor
comparison. The current bound is recorded below. Run it
with the same command as `compare_vulkan_style_changes`, replacing the
filter with `compare_vulkan_` to include both.

At `f0fcbeb56` the Linux style comparison passed all 796 retained
transitions. The peak on `transform[13]` dropped from 194 to 46 at
scale 1 and to 47 at scale 1.5. No pixel of that example was more
than 16 levels outside the other picture's local range at either scale.
Across all declarations the results were as follows.

| Scale | Exact inputs | Changed pixels | Absolute sum | Peak | Outside local range by over 16 |
| --- | --- | --- | --- | --- | --- |
| 1 | 1 / 399 | 847,269 | 4,540,883 | 130 | 76 |
| 1.5 | 1 / 399 | 1,645,222 | 6,787,004 | 112 | 37 |

The scale 1 peaks were on the card's rounded lower corners under
`contrast(200%)` and `color-dodge`. In the contrast crop, x = 290 to
298 and y = 160 to 166, the red channel on row 163 drops from 252
to 0 in both pictures. The intermediate pixel at x = 294 is 82 on
the processor and 212 on Vulkan. Both show a solid dark line from
x = 290 to 296 on row 164 and the same pale background on row 166.
The filter magnifies differences in partial coverage. The scale 1.5
peak was also on the lower left corner under `color-dodge`.

The isolated label failed at 45 degrees and scale 1. It produced 32
different pixels with a peak of 25 at (372, 19). At that position the
processor showed gray 227 and Vulkan showed gray 252. This is the top
of a vertical scrollbar thumb generated by the transformed overflow.
The earlier controls fixture forced both bars without any scroll range,
so it had no thumb. Replay now uses the control strips at integer scales
when a bar has a scroll range. The label test still compares every pixel
and checks for blue ink so a gray scrollbar cannot pass as text.
The `gpu::tests::thumbs::` tests separately exercise vertical and two-axis
overflow at scales 1, 1.5 and 2, including the native Ganesh comparison.

On Windows the following processor tests passed 30 unit tests and 11
integration tests. The existing Linux glyph test was ignored on Windows.

```sh
cargo test --locked --no-fail-fast -p div-compositor -p div-paint --lib -- gpu:: gpu_replay:: damage:: render::tests:: picture_comparison::
cargo test --locked --no-fail-fast -p div-engine -p div-paint --test native_resize_control_clip --test auto_scrollbar_fit_content --test clip_edge_aa
```

## Private Win32 presentation diagnostic

`cargo test --locked --release -p div-compositor --features vulkan-win32-test --lib -- private_desktop:: --nocapture`
requires a separate desktop object and hardware with presentation support.
The test uses only hidden HWNDs and never switches the input desktop. It
reports elapsed creation time and process working set after each surface,
device and first presentation. It checks that four 320 by 200 windows use
one context, suspends at zero extent and alternates sizes and scales.
Working set does not measure driver allocations in dedicated GPU memory.
The private desktop run is pending.

## Windows offscreen measurements

These release builds ran alongside other builds. Each row uses one process
and reports the median of five consecutive 32-frame batches after eight
warmup frames. The animation clock advances 16 ms per step. Wall time
includes updating the scene, recording and completing the draw, and
excludes presentation. CPU time uses process kernel and user time. Its
roughly 0.49 ms per frame granularity here limits the motion results.
Memory is the process working set sampled after each batch. First draw
is a single measurement from app creation through the first processor
frame, excluding process launch. It is sensitive to cold caches and load.

| Processor scene | Logical size | Scale | Wall ms/frame (range) | CPU ms/frame (range) | MiB | First draw ms |
| --- | --- | --- | --- | --- | --- | --- |
| List | 1000×800 | 1 | 5.149 (4.51–5.98) | 5.371 (3.91–5.86) | 30.8 | 143.37 |
| Board | 1000×800 | 1 | 26.171 (24.22–29.14) | 26.367 (24.41–28.81) | 59.9 | 494.09 |
| Canvas | 1200×800 | 1 | 4.258 (3.93–4.36) | 3.906 (3.91–4.39) | 28.7 | 28.86 |
| Motion | 640×680 | 1 | 0.640 (0.51–0.93) | 0.488 (0.49–0.98) | 24.8 | 23.58 |
| List | 1000×800 | 2 | 7.572 (7.30–8.43) | 7.812 (6.84–8.30) | 49.2 | 84.17 |
| Board | 1000×800 | 2 | 35.216 (31.83–36.58) | 33.691 (32.23–35.64) | 78.4 | 456.17 |
| Canvas | 1200×800 | 2 | 11.946 (11.87–12.09) | 11.719 (11.23–11.72) | 61.1 | 34.96 |
| Motion | 640×680 | 2 | 0.764 (0.58–0.96) | 0.977 (0–0.98) | 34.8 | 39.27 |

Run these two filters separately so list and board get fresh processes.
Set `DIV_BENCH_SCALE=2` for the second size. For Vulkan, add
`divui/drawing-bench-vulkan` to the features and set `DIV_RENDERER=vulkan`.
The offscreen Vulkan measurement waits for queue completion without
reading pixels. The original processor measurements predate the merge
of `next`. The comparison below reruns both paths with the merged code.

```sh
cargo test --locked --release -p divui --features drawing-bench --test drawing_bench -- drawing_bench_list --nocapture
cargo test --locked --release -p divui -p motion -p canvas-board --features drawing-bench --test drawing_bench --bins -- drawing_bench_board drawing_bench_motion drawing_bench_canvas --nocapture --test-threads=1
```

### Windows comparison after merging `next`

The same five-batch median method on a GeForce RTX 3090 gave these results
while other builds were running. Each cell gives processor / Vulkan.
The last column measures Vulkan initialization alone, after the first
processor frame. It excludes swapchain creation. The working set includes
shared pages, unlike the private memory measurement in the startup probe.

| Scene | Scale | Wall ms/frame | Process CPU ms/frame | Working set MiB | First software draw ms | Vulkan setup ms |
| --- | --- | --- | --- | --- | --- | --- |
| List | 1 | 3.091 / 1.804 | 2.930 / 1.953 | 32.1 / 110.9 | 26 / 42 | 168 |
| Board | 1 | 21.141 / 17.161 | 20.508 / 17.578 | 59.1 / 139.6 | 96 / 103 | 147 |
| Canvas | 1 | 3.060 / 1.681 | 2.930 / 0.977 | 33.9 / 115.8 | 42 / 39 | 168 |
| Motion | 1 | 0.353 / 0.524 | 0.488 / 0.488 | 25.8 / 108.5 | 41 / 40 | 152 |
| List | 2 | 6.813 / 2.054 | 6.348 / 1.953 | 51.5 / 112.6 | 38 / 41 | 172 |
| Board | 2 | 31.661 / 20.151 | 31.250 / 19.531 | 77.5 / 139.6 | 145 / 139 | 150 |
| Canvas | 2 | 12.472 / 6.283 | 12.207 / 5.859 | 69.2 / 140.8 | 50 / 49 | 166 |
| Motion | 2 | 0.330 / 0.654 | 0.488 / 0.977 | 36.2 / 108.4 | 54 / 60 | 199 |

Both builds used `drawing-bench,divui/drawing-bench-vulkan` with all three
packages selected, running list separately from the other filter.
`DIV_RENDERER` selected `processor` or `vulkan`. Timings include application
work and a GPU completion wait on each Vulkan frame. The list, board and
canvas improved at both scales. The board still exceeded a 60 Hz frame
budget. Motion was quicker on the processor, by less than 0.4 ms. These
are offscreen costs and cannot establish the display frame rate.

### Startup and handoff

Seven private desktop launches per path supplied by the project showed
why Auto should start with softbuffer. On Windows 11 the 1000 by 800
probe reached first presentation in a median 43 ms with the software
copy and 200 ms with OpenGL. Private memory at that point was 13 and
41 MB respectively. At two seconds it was 15 and 50 MB, with 17 and
93 MB committed. Only an explicit OpenGL preference creates that presenter.

The first policy treated animation, scrolling and window size as reasons
to prepare a device. The measured raster budget below replaces it. Explicit
Vulkan preferences still request setup immediately after the first
successful software presentation.

A worker loads Vulkan, creates the instance and enumerates adapters.
The window thread creates the native surface and checks presentation
support. Another worker creates the logical device and Ganesh, handing
over the context with rust-skia's checked `wrap_send`. If another
reference prevents transfer, the worker releases Ganesh and the window
thread recreates it on the prepared device. The event loop handles
completion notifications without waiting on either worker. It serializes
setup across windows so compatible windows reuse the first device.

Software animation uses the monitor refresh interval on Windows as well
as Linux. A Win32 resize can request a paint directly during modal sizing.
Auto takes over on a natural redraw. Explicit Vulkan requests also schedule
a draw when ready. The software presenter and both cached processor images
survive until Vulkan presentation succeeds. The startup probe keeps
`opening`, `window`, `presenter` and `adapter`, and adds `preparing` and
`vulkan` for the start of setup and first successful Vulkan presentation.

On Windows, `cargo test --locked -p div-compositor --features vulkan-win32-test --lib -- hidden_gdi_to_vulkan --nocapture`
filled an invisible HWND through GDI, prepared the device, checked that
there was no swapchain yet and presented twice to the same HWND. This
succeeded on the RTX 3090. The initial debug run took 71 ms to prepare
and 361 ms to create the chain, draw and present. The driver did not
expose `VK_EXT_headless_surface`. Vulkan WSI does not report the driver's
internal Windows presentation model. Neither the model nor continuous
visibility of the last GDI image can be inferred from API success. No
screen or window pixels were captured.

At `af55a41f0` the release run measured 74.09 ms for background preparation and
367.41 ms for the first swapchain draw and presentation on the hidden
320 by 200 window. The working set grew from 120.34 to 176.37 MiB
in a process that had also run the offscreen test. A separate debug
run split the 350.68 ms handoff into 313.44 ms for swapchain setup,
0.03 ms for acquisition and 34.98 ms for submission and presentation.
The next submission and presentation took 0.42 ms. These are single
observations. Swapchain setup still runs on the window thread and can
interrupt animation. The first software picture precedes all these
operations. The private desktop startup and idle comparison is pending.

```sh
cargo test --locked --release -p div-compositor --features vulkan-win32-test --lib -- hidden_gdi_to_vulkan vulkan_offscreen_pictures headless_swapchains --nocapture --test-threads=1
cargo test --locked --release -p divui --features startup-timing --test rest_memory -- --window --seven
cargo test --locked --release -p divui --features startup-timing --test rest_memory -- --window --software --seven
```

Run the last two commands only on a private desktop. For an animated
probe replace `--seven` with `--animate`. Use `--vulkan` on a still
probe to measure the forced switch.

### Moving the first driver work off the window thread

In a debug run on the same card, `vkCreateSwapchainKHR` alone took
392 ms for the first window and 37 ms for the second. Win32 presentation
calls can send synchronous messages to the owner of the window. Giving
the worker the application's window would also complicate closing the
window during setup.

On Windows the device worker now creates its own invisible, nonactivating
16 by 16 window. It creates and immediately destroys a FIFO swapchain
without acquiring an image or presenting to it. The worker destroys
the surface and window before handing the device over. It also runs
the first Ganesh texture copy on two small offscreen surfaces. Preparing
the swapchain alone had left about 46 ms in the first submission.
The app's window and its software presenter stay on the event thread.
The app's swapchain is still made at the next actual draw. Failure to
create the temporary window or its swapchain does not rule out the app
surface. An idle window that never requests a device pays none of this
cost. Windows sharing the device do not repeat the preparation.

Five fresh release processes on the busy Windows machine ran
`cargo test --locked --release -p div-compositor --features vulkan-win32-test --lib -- hidden_gdi_to_vulkan --nocapture --test-threads=1`.
Each filled two hidden 320 by 200 windows through GDI, presented twice
to each and verified that they shared a context. The first stayed open
while the second was measured. All five runs passed.

| Stage | First window median ms (range) | Second window median ms (range) |
| --- | --- | --- |
| Elapsed until device ready | 493.17 (473.38–517.47) | 1.88 (1.65–2.67) |
| App swapchain creation call | 3.40 (3.09–3.70) | 21.33 (19.09–23.77) |
| First draw through present including swapchain | 14.24 (13.71–15.76) | 24.86 (21.26–27.01) |

The temporary swapchain took a median 281.03 ms on the worker. The
process working set at device readiness was 155.61 MiB, then 158.77 MiB
after the first window presented and 182.48 MiB after the second. The
optimization moves work and allocations earlier in preparation. The
handoff can still exceed a display interval. These measurements exclude
time to first software picture and do not establish how a visible
window behaves. The private desktop probe adds `prepared` for the end
of worker setup and `switching` just before the first Vulkan draw.

### Hidden Windows startup and idle memory

The release `rest_memory` probe can keep the 1000 by 800 Win32 window
hidden. It checks visibility when opening and after every presentation.
The first attempt received no paint event in 15 seconds. In this mode
only, the frame scheduler now queues a redraw event through the event
loop proxy when a frame is due. The app, frame pacing, softbuffer and
Vulkan drawing paths are the same as in the normal startup probe.
The test fails if no picture reaches the presenter. It measures time
from process creation to the first successful software presentation.
Showing, focus, display scanout and visible continuity remain unmeasured.

```sh
cargo test --locked --release -p divui --features startup-timing --test rest_memory -- --hidden-window --seven
cargo test --locked --release -p divui --features startup-timing --test rest_memory -- --hidden-window --software --seven
```

The medians below come from seven fresh processes per mode while other
builds were running. The scale was 1. Memory uses decimal MB. Every run
presented one software frame, with no second draw and no Vulkan preparation
before the two-second idle sample.

| Mode | First present ms (range) | Private working set at first present MB | Private working set after 2 s MB | Private commit after 2 s MB |
| --- | --- | --- | --- | --- |
| Auto | 46.19 (41.93–54.46) | 12.44 | 12.44 | 13.56 |
| Software | 45.56 (39.30–55.95) | 12.41 | 12.41 | 13.52 |

The difference of 0.63 ms is small compared with the spread of both
sets of launches. The earlier 43 ms measurement used a visible window
on a private desktop, so the forced software row is the comparison
for this experiment.

Three further single launches replaced `--seven` with the flags below.
The monitor reported 240 Hz. The animation flag asks for continuous
frames of this small document. The first software picture counts as
frame one, and the spans run from the first to last software present.

| Flags after `--hidden-window` | First present ms | Software frames | Span ms | Total presents | Private MB after 2 s | Commit MB after 2 s |
| --- | --- | --- | --- | --- | --- | --- |
| `--animate --software` | 41.41 | 481 | 1997.99 | 481 | 12.45 | 13.57 |
| `--animate` | 44.79 | 141 | 579.38 | 478 | 104.15 | 209.78 |
| `--vulkan` | 50.41 | 1 | 0 | 2 | 102.78 | 208.31 |

The software animation completed 480 further presents in two seconds.
In Auto, preparation started at 46.41 ms and finished at 624.95 ms.
The first Vulkan draw ran from 628.10 to 650.68 ms, a gap of 26.56 ms
between the last software and first Vulkan presents. The handoff can
therefore interrupt several refreshes on a fast display. Live Rust
allocation fell from 3,386,844 bytes just before the draw to 187,604
bytes at handoff as the cached software image was released. Total
process memory remained substantially higher with the driver loaded.
Forced Vulkan on a still document prepared after the first software
picture, presented on the RTX 3090 at 708.92 ms and then stopped drawing.

### Projected label comparison bound

At `3de3c907a` all six Linux scrolling fixtures matched exactly after
the strip repair. The two isolated labels matched at scale 1. At scale
1.5 the 45 degree label differed on 36 pixels, with maximum RGBA
differences of 6, 6, 5, 0 at the tile edge near (255, 120). The label
comparison now limits every RGB channel to six levels and requires
exact alpha. It also checks the retained result against an independent
full GPU draw with zero tolerance. Processor comparisons with Chrome
are unchanged.

On Windows the RTX 3090 run found a peak of 27 levels at (255, 123)
in the same label. Restoring the one-pixel overlap used by the ordinary
raster tiles before cropping the patch brought all four Windows labels
to exact equality. The six-level bound remains for the two rasterizers.

### Windows hardware picture comparison

On the RTX 3090 all five tests passed with
`cargo test --locked -p divui --features drawing-bench-vulkan --lib -- compare_vulkan_ --nocapture --test-threads=1`.
All 796 retained style changes matched full Vulkan redraws exactly.
These totals compare the same recordings with processor drawing.

| Inputs | Scale | Exact | Changed pixels | Absolute sum | Peak | Outside local range by over 16 |
| --- | --- | --- | --- | --- | --- | --- |
| Paint trees | 1 | 38 / 161 | 258,239 | 695,990 | 188 | 4 |
| Paint trees | 1.5 | 34 / 161 | 565,320 | 1,312,301 | 218 | 4 |
| Live styles | 1 | 1 / 399 | 804,712 | 4,298,700 | 130 | 53 |
| Live styles | 1.5 | 1 / 399 | 1,656,712 | 6,390,481 | 112 | 12 |

### Linux verification at `af55a41f0`

The desktop filters above plus `scroll_notification_tests::` passed 19
platform and 37 app tests. The compositor and paint filters passed 18
and 20 tests respectively on llvmpipe. All five `compare_vulkan_` tests
passed. Both angles at both scales now gave exact projected labels and
all 796 retained style transitions matched full GPU redraws. The five
native raster option tests passed and the Linux FFI check succeeded.

At `09682a7e4` the Linux rerun passed 25 compositor tests with
`DIV_TEST_VULKAN_DEVICE=llvmpipe cargo test --locked -p div-compositor --features vulkan-comparison --lib -- --nocapture --test-threads=1`,
including headless swapchains. The same 56 platform and app tests passed.

## Choosing Vulkan from measured drawing cost

The first picture always uses software. In Auto, each window counts CPU
raster time for the last 250 ms. A repaint counts if it takes at least
1 ms and covers at least 1% of the physical window. Four or more such
repaints totaling 25 ms start preparation. A repaint over 8 ms covering
at least a quarter starts it immediately. These are wall times around
the software compositor, excluding the application, layout, recording
and presentation. An explicit Vulkan choice bypasses the budget.

Ten percent of a quarter second catches both scrolling scenes at 60 Hz.
Fifteen percent would miss the unscaled long page at 1000 by 800. Four
samples let the larger board qualify even at 15 frames a second. The
1 ms floor keeps cheap frames from accumulating on a 240 Hz monitor.
The area floor protects small controls against timing noise. The size
of the window and the type of event never trigger setup by themselves.

### Paired Windows replay

Run with `DIV_DRAWING_COST=1 cargo test --locked --release --no-fail-fast -p divui -p motion -p canvas-board --features drawing-bench,divui/drawing-bench-vulkan --test drawing_bench --bins -- drawing_bench --nocapture --test-threads=1`.
The Windows release build on the RTX 3090 measured both renderers on
each recording. Each column gives median CPU raster and Vulkan replay
in microseconds, the repaint number that starts preparation, and estimated
microseconds saved per frame after takeover. Stay means no switch and zero
savings. Replay includes waiting for GPU completion. Neither time includes
the window copy or presentation. Use these differences to compare drawing
work only. A window still shows software frames while the device starts.

The medians use 32 updates after the initial picture, ten for the 150 ms
hover. The animation clock advances 16 ms per update. The decision test
feeds each measured median cost and damage fraction at 60 Hz. The frame
numbers predict when preparation starts under those conditions.
Host load and individual frames can move a real decision in either
direction. Dimensions are logical pixels before the indicated scale.

| Scene | 1000 x 800 at 1 | 1000 x 800 at 2 | 2560 x 1440 at 1 | 2560 x 1440 at 2 |
| --- | --- | --- | --- | --- |
| List scroll | 2292 / 722 / 11 / 1570 | 8491 / 890 / 1 / 7601 | 11032 / 1079 / 1 / 9953 | 37007 / 1385 / 1 / 35622 |
| Long page scroll | 1809 / 571 / 14 / 1238 | 7190 / 748 / 4 / 6442 | 8288 / 770 / 1 / 7518 | 28687 / 914 / 1 / 27773 |
| Board | 12465 / 5754 / 1 / 6711 | 26729 / 6058 / 1 / 20671 | 12409 / 6575 / 4 / 5834 | 28641 / 7775 / 4 / 20866 |
| Canvas | 2805 / 1170 / 9 / 1635 | 10088 / 2699 / 1 / 7389 | 11663 / 3605 / 1 / 8058 | 47654 / 24411 / 1 / 23243 |
| Motion | 846 / 516 / stay / 0 | 289 / 471 / stay / 0 | 598 / 560 / stay / 0 | 377 / 3258 / stay / 0 |
| Spinner | 177 / 363 / stay / 0 | 206 / 321 / stay / 0 | 176 / 334 / stay / 0 | 241 / 453 / stay / 0 |
| Hover | 47 / 206 / stay / 0 | 77 / 212 / stay / 0 | 53 / 235 / stay / 0 | 90 / 325 / stay / 0 |
| Caret | 27 / 145 / stay / 0 | 27 / 166 / stay / 0 | 29 / 175 / stay / 0 | 31 / 237 / stay / 0 |
| Progress | 36 / 179 / stay / 0 | 55 / 211 / stay / 0 | 39 / 208 / stay / 0 | 51 / 262 / stay / 0 |

The virtual list has 10,000 rows. The long page has 300 ordinary rows.
Both scroll 12 CSS pixels per update. The other small cases rotate an
18 px spinner, change a button background on hover, blink an input caret
and grow an 8 px high progress bar. The board updates 50 of 1,000 cells.
Its median time in application updates and `begin_frame` alone was
37.89 ms at 1000 by 800 and scale 1. The following scene lookup took
5 microseconds. This measurement includes earlier work to produce that
scene in the first interval.

### Windows handoff and memory at rest

The following are individual hidden Win32 release probes. Run
`cargo test --locked --release -p divui --features startup-timing --test rest_memory -- --hidden-window`
with the flags in each row. Private working set and commit are decimal MB.
The release probe exits the loop, closes the window and waits one second
in the same process. Closing releases more than just Vulkan, so this gives
an upper bound on what an idle teardown could save.

| Flags | Presentations in two seconds | Private and commit at first software frame | At two seconds | After release |
| --- | --- | --- | --- | --- |
| `--hover` | 39 | 12.50 / 13.62 | 13.18 / 14.06 | unmeasured |
| `--animate` | 482 | 12.46 / 13.59 | 12.46 / 13.59 | unmeasured |
| `--vulkan --release-driver` | 2 | 12.41 / 13.53 | 102.30 / 208.71 | 85.34 / 147.03 |
| `--animate --vulkan --release-driver` | 481 | 12.39 / 13.50 | 103.69 / 210.03 | 86.36 / 148.96 |
| `--scroll --release-driver` | 339 | 18.24 / 19.44 | 111.15 / 218.12 | 93.49 / 156.78 |

The hover probe moves the pointer onto the button after first presentation,
checks the CSS transition ran, and fails if preparation started. The
animation-only probe requests frames with unchanged content. Neither
triggered the driver. With forced Vulkan, closing the still window returned
only 19% of the added private working set and 32% of added commit. There
is no idle teardown timer. Explicit preferences remain effective, and
idle windows do no frame work.

Before warming text, the 240 Hz probe with forced Vulkan and animation
measured 26.407 ms from the last software present to the first Vulkan
present. Swapchain setup took 8.411 ms, surface allocation 0.010 ms and
the document replay 0.087 ms. Acquire and copy took 0.310 ms together.
The Skia flush took 13.745 ms, submit 0.173 ms and present 0.228 ms.
The remaining time includes pacing and application work. The flush
includes deferred work and does not isolate individual driver operations.
Warming only the glyph pipelines helped the small probe, but the scrolling
page still spent 36 to 43 ms in its first flush. The Win32 worker now draws
the immutable recording from the last software picture into a temporary
offscreen surface. It flushes that surface before handing over the device.
Software continues presenting. The first Vulkan present uses the current
recording, even if scrolling or resizing continued during preparation.
The worker releases its temporary surface before handoff. Compatible
windows reusing an active device skip this cold start.

With this change the animation probe spent 0.108 ms in its first flush
and the gap was 13.622 ms, including 9.263 ms for swapchain setup.
The 300-row scrolling window started preparation 77 ms after first
presentation. The driver became ready 809 ms later. After 108 software
frames the gap was 16.220 ms, with 9.243 ms for the swapchain, 0.282 ms
for content replay and 0.137 ms for the flush. A busy redraw loop could
previously postpone preparation indefinitely by never going to sleep.
Div now advances pending setup after a redraw as well as on worker
notifications and before sleeping. A second run after the visibility
checks measured gaps of 12.468 ms for scrolling and 13.612 ms for forced
Vulkan with animation. The hover stayed on software for all 39 frames.

### Visibility

A hidden, minimized, occluded or zero-sized owner skips redraws and
cancels pending handoff. An in-flight driver call can finish. The worker
checks cancellation before continuing setup. Showing the window again
requests a fresh picture. Auto measures new work and explicit Vulkan
restarts after software presentation. The private desktop probe uses
`--window --vulkan --minimize` to minimize during setup, restore after
250 ms and check that drawing stopped and Vulkan eventually presented.
The separate `--hidden-window` probe deliberately simulates a mapped
window while keeping the real HWND hidden.

### Visible windows

The same release probe ran with `--window` on a separate Windows desktop
at 240 Hz. The hover stayed on software for all 38 frames at 16.1 MB of
private working set. The animation without changes stayed on software for
482 presentations at 15.1 MB. Scrolling switched to Vulkan after 926 ms
with 16.4 ms between the last software and the first Vulkan frame and
used 112.7 MB. The window minimized during setup stopped drawing and
presented with Vulkan after it was restored.

### Focused verification of the cost rule

The Windows filters passed 23 platform and 37 app tests, including the 36
scene and viewport combinations above and expiry between isolated repaints.

`cargo test --locked --no-fail-fast -p divui -p div-platform --features divui/startup-timing,divui/async --lib -- window_drawing:: visibility:: app::tests:: app_spec::desktop::tests:: desktop::tests:: window_recovery:: frame_pacing:: scroll_notification_tests::`

The hidden Win32 handoff and compositor filters passed 12 tests on the
RTX 3090. One test canceled preparation during loading, after the native
surface was created and after the worker signaled completion. Each time
the window owner was released. New setup and presentation on the same
hidden window succeeded. Testing cancellation directly leaves the actual
minimize and restore events for the visible probe above.

`cargo test --locked -p div-compositor --features vulkan-win32-test --lib -- hidden_cancel_and_restart_on_the_same_window hidden_gdi_to_vulkan gpu::tests:: --nocapture --test-threads=1`

All five tests passed with
`cargo test --locked -p divui --features windows,async --test native_raster_options`.

### Linux verification at `cbf462651`

The same 23 platform and 37 app tests passed with `divui/linux,divui/async`.
All five native raster tests passed with `linux,async`. The headless
compositor passed 25 tests and all five picture comparisons passed.
All 398 transitions between 399 style inputs at each scale matched full
Vulkan redraws exactly. The effects comparison against the CPU
gave 48 of 161 exact pictures at scale 1 and 43 of 161 at scale 1.5.

- `DIV_TEST_VULKAN_DEVICE=llvmpipe cargo test --locked -p div-compositor --features vulkan-comparison --lib -- --nocapture --test-threads=1`
- `DIV_TEST_VULKAN_DEVICE=llvmpipe cargo test --locked -p divui --features drawing-bench-vulkan --lib -- compare_vulkan_ --nocapture --test-threads=1`

For the 1000 by 800 headless text window on llvmpipe, glibc reported
1.95 MB live before opening, 33.76 MB after device creation, 38.25 MB
after five presentations and 2.15 MB one second after closing. The last
window released the context and instance, as checked with weak references.
The allocator recovered over 99% of the added live bytes for reuse but
kept 66.44 MB reserved at all four samples. The counters exclude direct
driver mappings and cannot establish private working set or commit.
Auto rejects llvmpipe. This diagnostic gives no evidence that releasing
an idle hardware device on Linux would return most memory to the system.

## Covered windows draw once

A window that the system reports as completely covered stops drawing. On a
plain X server a second window can cover the first before its first frame, so
the first one stayed without a picture and `tests/multi_window.rs` ran into its
time limit on the CI machine. A covered window now draws its first frame and
pauses after it.

## Sources

- Original work from Vulkan 1.1, KHR surface and swapchain semantics and
  the Win32, Xlib, XCB and headless surface extensions. Window handles use
  the existing `raw-window-handle` 0.6.2 dependency.
- New optional Rust dependency `ash` 0.38.0+1.3.281 (M0025, MIT or Apache-2.0),
  with `loaded` only. It uses the existing `libloading` 0.8.9.
- Skia's Vulkan build includes Vulkan Memory Allocator (M0026, MIT) and uses
  Vulkan headers (M0027, Apache-2.0 and BSD-3-Clause).
  The CLI and demo generators include the Skia notices
  when ash is linked. The allocator notice is the pinned commit's LICENSE.txt.
- The Div benchmark's list and board scenes and shared scene data, and
  Div's canvas-board and motion examples. The timing harness is original.
- Existing Div fixture builders and everyday CSS paint input trees.
- Existing windows-sys 0.61.2 bindings for Win32 monitor and display
  configuration queries and for the private desktop diagnostic.
