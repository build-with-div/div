# Memory for retained layout and point queries, 31 December 2026

## What the engine keeps

In an earlier prototype that compressed only the cache, a 2,000-row
component list still held 30,004 fragment slots in the displayed
tree. Another 8,000 belonged only to cached results. Counting each
child allocation once, the 1,032-byte slots alone took 39.22 MB.
That prompted the change to the displayed tree as well.

In `crates/div-layout/src/fragment.rs`, a box, line or text run now
takes 344 bytes on this host. Tables, fragmentation, special overflow
and other uncommon geometry use a separate `FragmentDetails`. Reading
a field follows the fragment's reference or the empty default. A write
creates the record or separates it from other copies. The displayed
tree and the layout cache can still share an immutable result.

The split matters. An early prototype put the scroll area in this
record and used 84.51 MB of live Rust allocations on the running
example. Ordinary boxes have scroll areas too. Keeping them inline
avoids allocating a separate record for almost every box. The layout
check in `retained_check.rs` still names every field of both structs
and compares against a full layout. An omitted field fails to compile.

The cache key in `pass_cache.rs` keeps the less common table, border,
scrollbar and fragmentation inputs together when present.

In `perspective.rs`, a pass can share up to eight recent transforms.
A match requires the same immutable computed fields and the complete
physical reference rectangle. A parent projection always resolves
separately. The table goes away at the end of the pass.

## Migrating low-level Rust code

Before the first alpha, callers of `div_layout` that build a
`Fragment` with a struct literal need to switch to `Fragment::new_box`
or `Fragment::new_text`, then assign overrides. For example, a box
with a decoration clip can be built with the following code.

```rust
use div_dom::NodeId;
use div_geometry::{PhysicalOffset, PhysicalRect, PhysicalSize};
use div_layout::Fragment;
use div_text::ShapeResult;
use std::sync::Arc;

fn clipped_box(node: NodeId, size: PhysicalSize) -> Fragment {
    let mut fragment = Fragment::new_box(node, size);
    let clip = PhysicalRect::new(PhysicalOffset::zero(), size);
    fragment.decoration_clip_rects.push(clip);
    fragment
}

fn text_run(
    node: NodeId,
    size: PhysicalSize,
    shape: Arc<ShapeResult>,
    text: String,
) -> Fragment {
    Fragment::new_text(node, size, shape, text)
}
```

Replace patterns that destructure a moved field with a read through
the fragment, such as `fragment.overflow_rect`. To move a collection
out of a mutable fragment use
`std::mem::take(&mut fragment.decoration_clip_rects)`. For an optional
value use `fragment.break_token.take()`. An access through `DerefMut`
borrows the fragment as a whole. Read or copy a needed value before
borrowing the children mutably. The public `divui` and C APIs are
unchanged.

The fields that now use the extra record are `anonymous_layout_box`,
`principal_box_rect`, `grid_tracks`,
`paint_background_color_override`, `forced_break`, `text_combine`,
`overflow_rect`, `viewport_scrollport`, `fragmentation_visual_offset`,
`fragmentation_visual_offsets`, `box_geometry`, `authored_projection`,
`sticky_timeline_geometry`, `positioned_fragmentation`,
`promoted_transform_ancestors`, `multicol_fragmentation`,
`fragmentation_writing_direction`, `decoration_paint_block_size`,
`collapsed_border_segments`, `collapsed_table_border_data`,
`collapsed_table_section`, `decoration_clip_rects`, `table_part`,
`table_column_background_inline_offset`,
`table_column_background_positioning`, `decoration_slice`,
`break_token` and `float_exclusions`.

The example above ran as a separate integration test in the
layout crate. It checked both constructors, the shape reference
and taking the clip rectangles from a copy without changing the
original. The paint tests in `picture_tests.rs` and
`text_paint_tests.rs` also use the constructors.

## Pointer targets

In `crates/div-engine/src/hit_geometry.rs`, axis transforms retain their
original single-precision representation. An explicit matrix retains
all sixteen doubles even if it represents an identity or a translation.
The forward and inverse mappings, clip contours and their parent links
belong to one hit map. Siblings share the inherited clip path. Crossing
a structural boundary copies only the links whose parent changes.

After two point queries against a large map, `hit_map.rs` can retain
a shorter list of possible on-screen targets. The list follows the
existing stacking order. A box can be left out if the whole viewport
projects above it or the whole viewport projects below it. For a
matrix the bounds follow the operations of the inverse projection,
including the depth calculation and final float conversion. An
uncertain projection stays in the list. Outer SVG shapes can receive
hits outside their box and always stay.

The first two queries, maps with fewer than 256 entries, and points
outside the tested viewport all use the complete list. If more than
a quarter of the entries remain, the engine discards the index. An
invalidation discards it along with the geometry. Client rectangle
queries still use the complete source geometry.

## What happens when a page closes

After the replacement layout stops referring to removed nodes, the
engine can release the spare hit map. The occupied prefix of the
handle table stays at its original indices. A free handle keeps both
its index and its next generation even if a long empty tail is dropped.
Counts still include the temporarily unallocated slots.

In `crates/div-dom/src/layout_changes.rs` a page has 1,024 logical
indices. A contiguous suffix of at least half a page can share its
last blank record if every slot in the suffix was reset by this batch.
Writing any shared slot expands the page first. Cloning, iteration and
reuse preserve the indices. The document never infers that a slot
released in some earlier batch is still blank.

## Measurements

This compares `6283211736` with `e42965e234`. The measurements used a
worktree at `9d015015df` and the change was committed on top of
`05554f3a58`. The engine sources on all three base revisions
were identical. The files in the change matched the measured versions
byte for byte.

The Windows ARM64 release probes used Rust 1.101.0 and the same
Vulkan-enabled Skia archive for software rendering. Each pair used
fresh processes with alternating order. Tables report medians, before
→ after. One MB is 1,000,000 bytes. Live bytes count Rust allocations.
Private working set also reflects native allocations, allocator slack
and residency. These figures overlap.

The probes ran as application binaries. The engine tests separately
enable `check-retained-layout` to compare a reused result to a fresh
one. The timing builds omit this second layout.

### Mounting and drawing a list

Six pairs per case rendered a first bitmap at 1,000 × 800. Memory
was sampled with that bitmap live. Mount times the call to mount
the view. Layout is the engine's cumulative layout time through
the first frame and can overlap with mounting.

| Rows | Live MB | Private MB | Mount ms | Layout ms |
|---|---:|---:|---:|---:|
| 5,000 basic | 44.468 → 30.384 (-31.7%) | 54.204 → 37.261 (-31.3%) | 147.00 → 142.26 (-3.2%) | 68.43 → 63.15 (-7.7%) |
| 5,000 styled | 44.466 → 30.381 (-31.7%) | 54.229 → 37.263 (-31.3%) | 170.04 → 164.35 (-3.3%) | 66.76 → 61.69 (-7.6%) |
| 2,000 components without preset | 108.011 → 57.062 (-47.2%) | 124.713 → 68.856 (-44.8%) | 322.61 → 303.40 (-6.0%) | 187.32 → 167.38 (-10.6%) |
| 2,000 components | 109.534 → 58.586 (-46.5%) | 126.665 → 71.064 (-43.9%) | 380.75 → 385.22 (+1.2%) | 180.38 → 167.28 (-7.3%) |

### Pointer tests

The benchmark used a 480 × 330 viewport at 100% scale. Each of six
pairs of processes ran 32 steps. A client-rectangle read built the
map after a scroll. The next 96 point queries include deciding whether
to build the shorter list. The timing columns give the median step
per process after the first three. First map counts additional live
Rust bytes from the first read, including its returned rectangles.

| Page | Rows | First map, live MB | End live MB | End private MB | Map, ms | 96 queries, ms |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| Plain | 3,500 | 1.58 → 0.53 | 16.92 → 8.20 | 25.68 → 13.09 | 0.44 → 0.38 | 3.80 → 0.11 |
| Clipped empty rows | 3,500 | 1.58 → 0.53 | 16.93 → 8.21 | 25.61 → 12.96 | 2.09 → 0.32 | 3.83 → 0.11 |
| Three clips | 750 | 8.91 → 1.51 | 33.33 → 13.59 | 45.95 → 19.54 | 2.40 → 1.09 | 2.77 → 0.15 |
| Ten clips | 300 | 19.57 → 1.31 | 40.54 → 11.30 | 63.34 → 17.60 | 3.17 → 1.13 | 2.57 → 0.24 |
| Translated | 750 | 2.77 → 0.86 | 19.90 → 8.88 | 30.36 → 16.67 | 1.65 → 1.08 | 1.61 → 0.10 |
| Rotated | 750 | 4.27 → 2.19 | 28.64 → 12.41 | 43.44 → 22.22 | 2.52 → 1.75 | 1.54 → 0.18 |
| Perspective | 750 | 7.33 → 3.55 | 38.50 → 16.82 | 55.62 → 27.46 | 3.78 → 2.23 | 2.07 → 0.38 |
| Singular | 750 | 0.72 → 0.20 | 21.89 → 10.10 | 31.17 → 15.90 | 0.80 → 0.70 | 0.02 → 0.02 |

A separate run used 128 rows with style changes between scrolls, at
100%, 125%, 150%, 175% and 200% device scale. The two builds agreed
at all 40 checkpoints covering 245,760 pointer queries, 2,480 scrolls
and 480 software frames. The per-case fingerprints also cover
rendered bytes, client geometry and scroll offsets.

### Removing a page

A second probe kept one engine, software compositor and 640 × 480
window-sized target alive through 5 cycles. Each cycle mounted a
scrollable list, drew it, scrolled, removed it and drew the empty page
three times. The probe compared pixels, hit tests and client geometry,
rejected the stale handle and checked that the engine reported one
live node slot at the end of every cycle. Each pair of programs gave
the same fingerprints throughout.

These are medians of 4 process pairs, before → after. The memory
columns show the last cycle in MB. Empty means after the last empty
frame with the same engine and compositor. The time columns use the
median cycle of each process and include the comparison probe.

| Rows | Mounted live MB | Empty live MB | Mounted private MB | Empty private MB |
| --- |  ---: | ---: | ---: | ---: |
| 8,192 plain | 43.96 → 21.48 | 13.82 → 2.48 | 66.50 → 36.64 | 58.35 → 30.42 |
| 2,048 with text | 30.48 → 16.35 | 11.17 → 4.52 | 46.30 → 29.70 | 46.40 → 29.43 |
| 4,096 distinct styles | 54.24 → 42.80 | 7.97 → 2.10 | 64.57 → 56.89 | 66.31 → 54.64 |
| 2,048 clipped and rotated | 38.92 → 19.85 | 10.97 → 4.31 | 61.68 → 37.58 | 61.68 → 31.83 |

| Rows | Mount and scroll, ms | Remove and draw once, ms | After dropping both, live MB |
| --- |  ---: | ---: | ---: |
| 8,192 plain | 75.60 → 61.61 | 11.25 → 9.39 | 0.03 → 0.03 |
| 2,048 with text | 65.56 → 56.35 | 8.26 → 7.92 | 0.03 → 0.03 |
| 4,096 distinct styles | 192.82 → 186.36 | 9.86 → 8.35 | 0.03 → 0.03 |
| 2,048 clipped and rotated | 122.39 → 112.22 | 10.90 → 8.63 | 0.10 → 0.10 |

The allocator can keep freed blocks. Live bytes show what Rust still
owns. A reduction in live bytes need not reduce the private working set
by the same amount.

We also ran 8 pairs of processes with 12 cycles each for the 2,048
clipped and rotated rows. After the last empty frame, Rust held
10.97 → 4.31 MB (-60.7%) and the private working set was
56.52 → 28.59 MB (-49.4%).

### Scrolling and gallery

A 1,000 × 800 logical viewport alternated between scroll offsets
123 and 36 for 272 frames. The six pairs per case agreed at all
four captures. The times are for the last 255 frames per process.

| Rows | Scale | Live Rust MB before | After | Median ms before | After | p95 ms before | After |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| 5,000 basic | 100% | 44.47 | 30.38 | 0.786 | 0.728 | 1.530 | 1.427 |
| 5,000 styled | 100% | 44.47 | 30.38 | 0.875 | 0.805 | 1.838 | 1.732 |
| 2,000 components | 100% | 109.53 | 58.59 | 1.080 | 1.036 | 2.107 | 2.091 |
| 5,000 basic | 150% | 48.52 | 34.44 | 1.193 | 1.095 | 2.611 | 2.132 |
| 5,000 styled | 150% | 48.52 | 34.43 | 1.395 | 1.287 | 2.788 | 2.541 |
| 2,000 components | 150% | 113.87 | 62.92 | 1.579 | 1.506 | 3.062 | 3.025 |

Two process pairs per case ran a longer series of 4,096 changes.
Each pair matched at all 288 checkpoints including visible geometry.

### After 4,096 changes

| Rows | Private MB before | After | Change | p50 ms before | After | Change | p95 ms before | After | Change |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| 1,200 plain | 27.72 | 23.50 | -15.2% | 1.492 | 1.224 | -18.0% | 3.116 | 2.279 | -26.8% |
| 500 component | 55.77 | 39.08 | -29.9% | 2.942 | 2.232 | -24.2% | 5.485 | 4.141 | -24.5% |

The component gallery used four pairs of counting builds. All 753
frame fingerprints matched. The allocation column counts Rust
allocations and reallocations since the preceding reading, including
stages omitted here. Released means after dropping the app.

| Stage | Live MB before | After | Change | Private MB before | After | Change | Allocations before | After | Change |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| mounted | 36.35 | 26.95 | -25.9% | 57.35 | 45.57 | -20.5% | 1,625,145 | 1,624,967 | -0.0% |
| before hover | 43.57 | 33.04 | -24.2% | 70.32 | 57.16 | -18.7% | 234,607 | 232,833 | -0.8% |
| open a menu (6/6) | 41.90 | 31.57 | -24.6% | 77.14 | 62.61 | -18.8% | 2,514,567 | 2,487,992 | -1.1% |
| drag the window's size | 54.07 | 38.77 | -28.3% | 81.51 | 64.08 | -21.4% | 12,843,472 | 12,775,244 | -0.5% |
| scroll 40px | 53.95 | 38.73 | -28.2% | 80.18 | 62.77 | -21.7% | 2,046,254 | 1,988,414 | -2.8% |
| released | 1.37 | 1.37 | +0.0% | 72.04 | 64.03 | -11.1% | 37,618 | 37,618 | +0.0% |

### One moving or fading element and a scrolling list

Four pairs per row, plus 16 independent pairs for the repeated
basic list run. A fade changed opacity. Movement changed the transform.

| Rows | Fade ms | Move ms | Scroll ms |
|---|---:|---:|---:|
| 5,000 basic | 1.410 → 1.010 (-28.4%) | 2.790 → 1.633 (-41.5%) | 0.725 → 0.711 (-1.9%) |
| 5,000 basic, longer rerun | 1.324 → 1.064 (-19.6%) | 2.845 → 1.617 (-43.2%) | 0.769 → 0.706 (-8.1%) |
| 2,000 components | 4.334 → 3.277 (-24.4%) | 7.262 → 4.710 (-35.1%) | 1.078 → 1.079 (+0.1%) |
| 2,000 clipped and translated | 12.583 → 10.010 (-20.4%) | 13.238 → 10.836 (-18.1%) | 17.044 → 14.422 (-15.4%) |

The longer run supports the direction of the changes for the
basic list. On the component list with the preset, mounting took
4.47 ms longer even though layout was faster. The shorter scroll
test for that list changed by 0.001 ms. The longer series above
showed a small improvement.

Six additional pairs ran `crates/div-engine/examples/v02_perf.rs`
as an application with `LATENCY_SAMPLES` set to `INTERACTIONS`.
The test alternated one element's opacity and rendered the scene
10,000 times. Median throughput was 8,257 → 8,596 updates per
second, and the median of the input-to-present p95
readings was 0.189 → 0.171 ms. The 100-animation benchmark was
effectively unchanged at 747 → 744 frames per second. These are
offscreen timings with no refresh-rate limit.

### Less common geometry

In each layout, 300 rows of three text cells scrolled for 12 updates
in a 480 × 330 logical viewport at 150% scale. Every third update
also changed a row's height and color. Each of the four process
pairs matched at 1,152 hit tests and the three captures of software
pixels and client rectangles per case. The first update includes
scene recording. The later update times exclude the pointer and image
checks.

| Layout | End live MB | End private MB | Initial layout and scene ms | Scroll update ms | Scroll and edit ms |
|---|---:|---:|---:|---:|---:|
| Inline blocks | 13.963 → 7.261 (-48.0%) | 21.537 → 13.408 (-37.7%) | 25.352 → 19.850 (-21.7%) | 0.286 → 0.256 (-10.7%) | 1.724 → 1.283 (-25.5%) |
| Collapsed table | 21.855 → 16.616 (-24.0%) | 32.176 → 25.487 (-20.8%) | 45.254 → 39.358 (-13.0%) | 5.783 → 5.781 (-0.0%) | 15.458 → 15.796 (+2.2%) |
| Grid | 12.095 → 7.058 (-41.6%) | 19.048 → 13.142 (-31.0%) | 22.016 → 20.861 (-5.2%) | 0.318 → 0.240 (-24.5%) | 1.691 → 1.196 (-29.3%) |
| Flex | 12.243 → 6.779 (-44.6%) | 19.692 → 12.677 (-35.6%) | 31.672 → 28.415 (-10.3%) | 0.330 → 0.256 (-22.5%) | 1.887 → 1.245 (-34.0%) |
| Rounded clips | 14.759 → 7.394 (-49.9%) | 23.294 → 13.840 (-40.6%) | 21.160 → 19.792 (-6.5%) | 0.335 → 0.258 (-23.0%) | 1.528 → 1.027 (-32.8%) |
| Rotation and opacity | 15.881 → 7.721 (-51.4%) | 26.649 → 17.117 (-35.8%) | 42.650 → 39.044 (-8.5%) | 21.398 → 20.619 (-3.6%) | 42.517 → 43.089 (+1.3%) |
| Floats | 44.048 → 38.199 (-13.3%) | 55.489 → 47.458 (-14.5%) | 36.389 → 28.808 (-20.8%) | 0.311 → 0.281 (-9.6%) | 13.319 → 11.796 (-11.4%) |
| Relative offset | 14.042 → 7.554 (-46.2%) | 21.711 → 14.328 (-34.0%) | 21.881 → 20.390 (-6.8%) | 1.191 → 1.179 (-1.0%) | 3.342 → 3.636 (+8.8%) |
| Sticky cells | 16.203 → 9.104 (-43.8%) | 28.328 → 20.267 (-28.5%) | 42.350 → 39.401 (-7.0%) | 22.068 → 20.962 (-5.0%) | 46.503 → 44.620 (-4.0%) |
| Scrollable cells | 15.250 → 8.548 (-43.9%) | 24.410 → 16.142 (-33.9%) | 33.170 → 30.820 (-7.1%) | 0.569 → 0.550 (-3.2%) | 2.120 → 1.759 (-17.0%) |

Three edit times increased in the four-pair run. A second run of
those three cases used 12 pairs with 24 updates each. Every pair
matched at 2,304 point queries and five captures per case. The
table went from 16.64 to 15.81 ms, rotation with opacity from
49.13 to 46.72 ms and relative offsets from 3.97 to 3.60 ms.
The direction differed across runs, so these timings do not
establish an edit speedup for those three layouts.

### When the application can unmount offscreen rows

This separate comparison used only the changed engine. The same
2,000 fixed-height rows were mounted using `For` or `VirtualFor`.
The latter kept four or 24 spare rows. Six processes per mode
matched at each of 129 image fingerprints and every scroll offset,
including the last page. Times include drawing into a bitmap.

| Mode | Initial divs | First bitmap ms | First live MB | First private MB | Median 12 px step ms | Median jump ms |
|---|---:|---:|---:|---:|---:|---:|
| All rows | 12,001 | 369.86 | 58.59 | 71.03 | 1.046 | 1.080 |
| Four spare | 117 | 12.90 | 5.64 | 8.42 | 0.920 | 5.128 |
| 24 spare | 237 | 17.21 | 6.27 | 9.35 | 0.851 | 9.119 |

The 96 small steps move through consecutive rows. The 32 jumps
include switches between the top, middle and end. Remounting
rows makes these jumps more costly. This requires an explicit
application choice because offscreen rows can lose local state.

## Checks

Tests exercise allocation on first write, copy independence, plain
line storage, transform reuse, crossing clip paths, viewport
boundaries, stale handles after repeated replacement, and writes to
a compressed page with live neighbors.

A deterministic sequence changed 40 nodes at five display scales.
All 2,560 checkpoints matched across 20,480 edits, including 1,110
animation starts. The fingerprints cover software pixels, computed
values and dropped declarations.

On Windows ARM64 the release tests for the six engine crates passed
9,054 cases in 228 test binaries. 7 cases were marked ignored.
A focused run of the libraries and six rendering test targets also passed
2,255 cases with 4 ignored. These runs overlap. The headless
example matched the original seven-script and emoji image. All 93 pages
matched. The gallery checked 60 frames in each of 11 interactions against
fresh drawings. The native ABI check verified 165 symbols and ran all
41 C and 35 C++ examples.

The full local software comparison repeated the
[software frame procedure](2026-12-31-software-frame.md) under
`python tools/qualification/census_lock.py run --wait --write-dir out`.
The 5,932 expanded-v36 fixtures and 1,124 Grid and dialog coverage cases
at four profiles matched Div `23051844` on this host. All 28,224 pairs
of RGBA and PNG digests matched, with no missing or extra results.
The sorted manifest had SHA-256
`55e6f51ae741c248cb7388e2156ad3cc22652ee1d44b08e44c12e22a284e6a6f`.

For the page comparison, `DIV_REST_COMPARE` pointed to the directory
recorded on `23051844`. The gallery was built with the same Skia
configuration as the engine tests.

```text
cargo test --locked --release --no-fail-fast -p div-engine -p div-layout -p div-style -p div-paint -p div-dom -p div-compositor --features div-compositor/vulkan --tests
cargo test --locked --release -p divui --features startup-timing --test rest_pages
cargo test --locked --release -p divui --features startup-timing --test rest_memory -- --measure --seven
cargo build --locked --release -p div-compositor -p components-gallery -p chart-dashboard --features div-compositor/vulkan
out/cargo-lean/release/components-gallery.exe --frame-times --check
cargo build --locked --release -p div-ffi --features div-compositor/vulkan
python tools/ffi/verify_abi.py --library out/cargo-lean/release/div_ffi.dll
python tools/release/build_v02_linux.py --verify-source
python tools/accountability/audit.py --repository-only
python tools/licensing/generate_notices.py --check
```

The release source, repository-only audit, notice, formatting and diff
checks passed. Clippy reported no warnings on changed lines. The Windows
runs used the ARM64 Vulkan Skia archive and a 4 MiB Rust test stack.

### Local Vulkan checks

The NVIDIA RTX Spark N1X on this Windows ARM64 host passed the ten
compositor tests and the three Win32 tests with hidden windows.
Comparing Vulkan with software, six pictures matched exactly. Rounded
corners differed at 70 and 121 pixels and text at 1,965 and 1,484
pixels, at 100% and 150% scale respectively. All ten diagnostic
records matched the results from `23051844`, including the counts,
channel differences and first affected pixel.

In a separate offscreen probe, two Vulkan compositors drew the same
scene. One retained the previous content, the other drew the whole
scene every time. Each of the 680 readbacks matched byte for byte
within each build and all 30 sequence fingerprints matched across
builds. The probe scrolled plain and translated clipped lists of 500
rows, moved and recolored a box, and redrew an unchanged scene. Each
case ran for 24 frames at 640 × 480 logical pixels and five scales
from 100% to 200%, then 16 frames at 3,840 × 2,160 physical pixels.

```text
cargo test --locked --release -p div-compositor --features vulkan-win32-test --lib -- gpu::tests:: private_desktop:: --nocapture --test-threads=1
```

These comparisons use the earlier Div output on the same host.
They do not establish browser parity, GPU performance or release
qualification.

## Sources

Original work in the DOM, layout, paint and engine crates and the
measurement programs. No new dependencies.
