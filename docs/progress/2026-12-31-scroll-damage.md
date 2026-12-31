# Repainting and presenting small changes, 31 December 2026

## What a frame reads

In `crates/div-dom/src/layout_changes.rs`, each group of 128 node
indices remembers answers to five fixed style questions. The renderer
asks about native and LCD text, layers, promoted transforms and scroll
snap. A write to any node clears its group's answers. New nodes,
detached nodes, clones and reused slots follow the same rules as a
scan. Arbitrary closures passed to `Document::has_style` still run.

In `crates/div-paint/src/paint_order.rs`, a paint walk can look up
source order more than once. Its first lookup follows the tree links
and the ordering of flex and grid children. Further lookups in the
same walk can use that order. The ranks live only during the immutable
walk. A sparse document can store only the reachable indices. Nested
walks restore the outer order. The engine can use the same ordering
rules for pointer targets.

## What a frame draws

In `offscreen.rs`, a translated clipped row can be left out only if
both the original and moved bounds are safely offscreen. Visible
overflow still needs the descendants. A later sibling can change when
an earlier sibling's outline is drawn, even if only the outline is
visible. Tests move a row back into view and check overlapping ink.

In `select_arrow.rs`, the arrow now goes through the same recording
interface as the rest of the select. Adding the select case to
`native_controls_do_not_widen_the_damage` before this fix reported
the whole 320 × 240 viewport at scale one. The focused test now
passes at every scale it checks.

In `damage.rs`, if paint chunks have the same owners and occurrences
in the same order, each old position already identifies its new
partner. Changes to the order still use the lookup and subsequence
comparison. A vertical scroll at unit scale can move repeated wide,
flat fills under a hard rectangular clip. This needs at least three
matches, integer coordinates and one common shift. Other ink, changed
content and newly exposed strips still receive damage. Independent
scrolls with conflicting shifts fall back to damage.

## What the window receives

Copying pixels in memory can change every pixel in the scroller.
`partial_raster.rs` reports the full shifted clip once. For tiles
crossing its edges, it adds only the portions outside the clip.
For a large scrollable area, the software compositor
can instead report the old and new scene damage in physical pixels.
It merges rectangles only by enclosing them, keeps at most 64 and
uses the smaller report only if it costs at most half the clip area.
Dense, empty or uncertain reports use the regular update. This
bounds the work sent to a presenter holding the previous image.

A viewport control can cover some of the same pixels as the tiles
under it. In `div-compositor/src/lib.rs`, the tile report checks
each clipped rectangle against up to four preceding entries. It
combines two rectangles only when one contains the other or they
span the same rows or columns and touch or overlap. The copy
includes no new pixels. The limit keeps this a single pass even
when many changes are far apart.

## Local comparison

The two release builds compare `e42965e234` with `c2ace9c386` on
Windows ARM64. The new version was measured on `f026ef2ea3`
and committed on `3985c47c03`. The engine files on those three
base revisions were identical. The changed files match the
measured versions byte for byte. Each process used the same
application code and workload as its partner. The order alternated
to limit the effect of drift on a shared machine.

Times are medians across processes of the indicated statistic per
process. A lower time is faster. Private memory is the process's
private working set. Live memory counts bytes requested from the
Rust allocator and still held. MB are decimal.

### Drawing a scrolling list at 4K

At 150% scale, a viewport of 2,560 × 1,440 logical pixels produces
a 3,840 × 2,160 bitmap. Each of six pairs per case drew 64 frames
of 300 rows, scrolling by 12 logical pixels between frames. The
timings omit the first four frames. The reported area counts the
pixels a presenter would be asked to update after each scroll.
Raster is part of the time from scrolling to the software bitmap.
These measurements exclude the window system. A sample grid of the
bitmap matched in each case.

| Rows | Reported area, Mpx | Raster, ms | Scroll to bitmap, ms | Change | p95, ms |
|---|---:|---:|---:|---:|---:|
| Text and borders | 6.49 → 1.76 | 10.91 → 3.72 | 12.62 → 5.34 | -57.7% | 15.90 → 7.25 |
| Text | 0.78 → 0.78 | 1.58 → 1.59 | 2.74 → 2.70 | -1.2% | 4.54 → 4.52 |
| Borders | 6.35 → 1.03 | 5.04 → 1.55 | 5.75 → 2.16 | -62.4% | 8.14 → 3.03 |
| Hidden scrollbars | 6.48 → 1.71 | 11.23 → 3.13 | 13.02 → 4.78 | -63.3% | 15.55 → 6.62 |
| Solid rows and text | 8.29 → 8.29 | 12.90 → 3.89 | 14.69 → 5.49 | -62.6% | 17.41 → 7.47 |

### Preparing the scene

Ten pairs per case made 128 updates on 500 rows. Time ends when
the new scene is ready for drawing. It excludes drawing pixels
and presenting a window. The right column counts pairs in which
the median fell.

| Change | Time to scene, µs | Difference, µs | Faster pairs |
| --- | ---: | ---: | ---: |
| Typed color | 115.2 → 114.8 | -0.4 | 3/10 |
| Renderer color | 114.0 → 112.8 | -1.2 | 7/10 |
| Class | 114.0 → 116.2 | +2.2 | 1/10 |
| Translate a box | 229.6 → 218.8 | -10.8 | 6/10 |
| Width | 215.2 → 219.1 | +3.9 | 6/10 |
| Left | 224.8 → 225.2 | +0.4 | 3/10 |
| Scroll | 115.0 → 112.6 | -2.4 | 7/10 |
| Scroll with clipped translations | 1,555.2 → 123.2 | -1432.0 | 10/10 |

### Longer lists

Six pairs per case ran 272 frames at 1,000 × 800 logical pixels,
alternating scroll offsets of 123 and 36. The four captures matched
in each pair. Times are for the last 255 frames per process.

| Rows | Scale | Live Rust MB before | After | Median ms before | After | p95 ms before | After |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| 5,000 basic | 100% | 30.38 | 30.38 | 0.710 | 0.556 | 1.275 | 1.039 |
| 5,000 styled | 100% | 30.38 | 30.38 | 0.787 | 0.755 | 1.562 | 1.465 |
| 2,000 components | 100% | 58.59 | 58.59 | 1.046 | 0.922 | 2.221 | 1.916 |
| 5,000 basic | 150% | 34.44 | 34.44 | 1.098 | 0.727 | 2.022 | 1.392 |
| 5,000 styled | 150% | 34.43 | 34.43 | 1.261 | 1.204 | 2.325 | 2.121 |
| 2,000 components | 150% | 62.92 | 62.92 | 1.513 | 1.187 | 2.901 | 2.467 |

Two pairs per case made 4,096 changes on 1,200 basic rows and
500 component rows. Each pair matched at all 288 checkpoints,
including visible geometry.

### After 4,096 changes

| Rows | Private MB before | After | Change | p50 ms before | After | Change | p95 ms before | After | Change |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| 1,200 plain | 23.75 | 23.71 | -0.1% | 1.252 | 0.802 | -35.9% | 2.400 | 1.905 | -20.6% |
| 500 component | 39.50 | 36.96 | -6.4% | 2.232 | 1.831 | -18.0% | 3.944 | 3.737 | -5.2% |

### Other work in a frame

The component gallery used four pairs of counting builds. All
753 frame fingerprints matched. The allocation column counts
Rust allocations and reallocations since the preceding reading,
including stages omitted here.

| Stage | Live MB before | After | Change | Private MB before | After | Change | Allocations before | After | Change |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| mounted | 26.95 | 26.95 | +0.0% | 45.64 | 45.59 | -0.1% | 1,624,967 | 1,607,446 | -1.1% |
| before hover | 33.04 | 33.04 | -0.0% | 57.03 | 57.06 | +0.1% | 232,832 | 85,766 | -63.2% |
| open a menu (6/6) | 31.57 | 31.57 | -0.0% | 61.86 | 64.24 | +3.8% | 2,487,992 | 1,663,285 | -33.1% |
| drag the window's size | 38.77 | 38.77 | -0.0% | 63.82 | 63.80 | -0.0% | 12,775,244 | 11,115,621 | -13.0% |
| scroll 40px | 38.73 | 38.73 | -0.0% | 62.44 | 62.50 | +0.1% | 1,988,414 | 833,534 | -58.1% |
| released | 1.37 | 1.37 | +0.0% | 63.41 | 63.82 | +0.6% | 37,618 | 37,096 | -1.4% |

In the same 4 pairs, each gallery interaction ran for 60 frames.
The times include the gallery's simulated present step, which copies
pixels in memory. The instrumented builds track allocations. The
following times include that overhead. The before and after columns
show total frame time in ms.

| Interaction | Before | After | Change | Paint recording ms | Raster ms |
|---|---:|---:|---:|---:|---:|
| hover | 28.52 | 7.56 | -73.5% | 4.95 → 2.89 | 18.88 → 1.20 |
| click a switch | 47.02 | 18.55 | -60.5% | 14.16 → 8.23 | 19.67 → 1.18 |
| type one letter | 40.15 | 16.48 | -59.0% | 11.16 → 6.69 | 19.31 → 2.14 |
| change a title | 32.02 | 9.82 | -69.3% | 4.89 → 2.99 | 19.20 → 1.12 |
| resize a field | 30.41 | 26.91 | -11.5% | 4.88 → 3.28 | 19.20 → 17.99 |
| open a menu (motion) | 30.38 | 11.73 | -61.4% | 5.15 → 3.10 | 17.05 → 2.14 |
| colour transition | 24.94 | 7.08 | -71.6% | 4.41 → 2.63 | 15.32 → 0.85 |
| opacity transition | 24.25 | 7.98 | -67.1% | 4.37 → 2.74 | 15.17 → 1.60 |
| scroll a long list 40px | 24.75 | 10.29 | -58.4% | 4.25 → 2.71 | 14.82 → 3.07 |
| drag the window's size | 71.13 | 66.19 | -7.0% | 4.36 → 3.05 | 14.41 → 13.75 |
| scroll 40px | 25.73 | 20.82 | -19.1% | 4.27 → 2.96 | 15.25 → 11.88 |

Across the run the count fell from 58.24 to 32.45 million
allocations and reallocations (-44.3%). Both builds peaked at
44.22 MB of live Rust memory. The private working set after hovering
rose from 54.78 to 58.10 MB.

### What fewer rectangles cost on Windows

A separate test replayed both gallery rectangle lists through the same
Win32 software presenter from `745f671a25`. A private, offscreen device
context held a top-down 32-bit bitmap. The test changed synthetic RGB
values inside the exact union of the rectangles before each transfer.
It used 31 client sizes and verified every pixel of every frame in
both passes. The timer covered the presenter's decision to copy all or
part of the image, pixel conversion, transfer and a GDI flush. It
excluded preparing the source image, rendering, validation and display
latency.

The presenter already fell back to full transfers for more than 64
rectangles or a summed area at least as large as the client area.
Accounting for those limits, the transfer request fell from
300.82 to 271.77 million pixels. Each pair of timed processes replayed
all 753 frames. The last column counts pairs with lower total time.
The first time column is the median total for each list and p95 is
per frame.

| Frames | Total ms | Change | p95 ms | Faster pairs |
|---|---:|---:|---:|---:|
| All 753 | 93.66 → 66.53 | -29.0% | 0.264 → 0.268 | 12/12 |
| 640 with different lists | 77.63 → 49.77 | -35.9% | 0.261 → 0.265 | 12/12 |


### Checking slower cases

In a short test of 300 rows at 150% scale, four pairs ran 12
updates each. The median on flex updates with a style change
rose from 1.087 to 1.231 ms.
On table scrolls it rose from 5.670 to 6.199 ms.

A second run used 16 new pairs and 32 updates. Times cover the
changes through the scene update. Every third update also changed
a style. Each pair agreed on the counts and fingerprint from the
geometry and hit tests. The table scroll went faster in eight of the
16 new pairs.

| Layout | First update ms | Scroll ms | With a style change ms | End private MB |
|---|---:|---:|---:|---:|
| flex | 27.859 → 28.537 | 0.257 → 0.247 | 1.179 → 1.168 | 12.91 → 12.95 |
| table | 43.038 → 41.899 | 6.366 → 6.614 | 15.895 → 15.467 | 25.79 → 25.79 |
| sticky | 40.963 → 23.891 | 21.935 → 5.042 | 44.796 → 11.205 | 17.95 → 20.09 |
| offset | 19.897 → 20.038 | 1.090 → 0.332 | 3.030 → 1.399 | 14.91 → 14.81 |

The sticky case used more private memory despite fewer allocations.
The processes made 10.52 and 0.76 million allocations
and reallocations. The peak live Rust values were
11.49116 and 11.49132 MB.

## Verification

### Retained frames, clipping and the displayed image

The scrolling and editing test used seed 174143 and 48 updates per
scene and scale. The bitmap and the image made from the reported
rectangles matched a fresh render on all 4,800 updates. The test
saw 1,848 pixel shifts.

The offscreen test compared a retained, culled rendering with a
new compositor drawing the scene with all layers recorded. The
three seeds, two modes, five scales, sixteen cases and 64 frames
per case gave 30,720 comparisons. All matched byte for byte,
including 13,769 frames with a scroll.

The software presentation test copied only the reported rectangles
onto the preceding displayed frame. Across 115 scenarios it matched
both the retained bitmap and a fresh render byte for byte on 1,370
frames, including 1,255 partial updates. These covered five scales
and small and large scroll steps, including 4K at 150%.

An earlier implementation still counted parts of tiles that overlapped
the shifted clip. It reported more area than the whole viewport in 23
scenarios. Trimming those tiles at the clip removed all 23 excesses
without adding rectangles in any of the 115 scenarios. At 1,000 × 800
and a one-pixel scroll step, ten updates of the solid rows went from
9,776,000 reported pixels in that trial to 8,000,000.

The gallery also drew 753 frames, including intermediate frames
from the interactions. Each frame matched a fresh drawing and the
display reconstructed by copying only the requested rectangles.
Each image fingerprint matched the preceding trial. That trial
trimmed the scroll clip but still reported overlap on 640 of
692 partial updates. The same scrollbar strip appeared three
times on a single scroll.

Combining rectangular areas reduced the total number of reported
copies from 19,472 to 701. Their summed area fell from 650,128,272
to 271,768,410 pixels. The union of the areas was unchanged in
size on every frame. The totals include an entire image for each
unknown update or resize. These are requests for copies. An actual
presenter can already have a cap on the work it will accept.

### Pointer targets

A separate run used 128 rows with style changes between scrolls, at
100%, 125%, 150%, 175% and 200% device scale. The two builds agreed
at all 40 checkpoints covering 245,760 pointer queries, 2,480 scrolls
and 480 software frames. The per-case fingerprints also cover
rendered bytes, client geometry and scroll offsets.

In a separate 500-row test at 125% scale, the two builds agreed
across ten workloads of 48 updates each. At each update the probe
checked the scene generation flags and hashed the complete software
bitmap and the results of 64 point queries.

A deterministic sequence changed 40 nodes at five display scales.
All 2,560 checkpoints matched across 20,480 edits, including 1,110
animation starts. The fingerprints cover software pixels, computed
values and dropped declarations.

On Windows ARM64 the release tests for the six engine crates passed
9,071 cases in 228 test binaries. 7 cases were marked ignored.
A focused run of the libraries and six rendering test targets also passed
2,270 cases with 4 ignored. These runs overlap. The headless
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

These checks compare Div builds on this machine. They do not
establish browser parity or release qualification.

## Sources

Original work in Div's DOM, engine, paint and compositor crates and
the measurement programs. No new dependencies.
