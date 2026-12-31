# Keep unchanged layout branches shared, 31 December 2026

## Retained layout

The engine refreshes scroll ranges and local transforms when a visual
change can move ink without a new layout. `refresh_fragment_overflow` in
`crates/div-layout/src/scroll_area.rs` used to save all the old scroll
areas in a vector. The transform and overflow passes then asked for
mutable access to every child list. A layout result cached for a later
measurement could share each of those lists, so updating one element
could copy almost the whole tree.

The refresh now resolves the parent's perspective on the way down and
compares each old scroll area with the result from its updated children
on the way back up. The transform uses the child's current offset.
Overflow keeps using the normal position of a sticky child. A shared
fragment stays in place until its transform, viewport, scroll area or a
descendant changes. The changed path still pays for the immediate
siblings in each list it must copy. A list already owned by this tree
can be updated in place through `fragment_children.rs`.

A change to a projective transform, or to the scrollbar space required by
the new range, still requests layout before the engine publishes a frame.
The layout pass and the retained refresh use the same area calculation.

## Local comparison

Compared `6eaba9aa` and `1f4d6510` on Windows ARM64 with the same release
profile, compiler (Rust 1.101.0), fonts and Skia build. MB are decimal.
The private working set is the process's resident private memory,
including native allocations and allocator slack.

A local example in `div-components` used `benches/list_costs/rows.rs`
with its 1000 × 800 headless app at scale 1. The first page held 5,000
32 px rows, each a block with 8 px left padding, a 1 px bottom border
and a text child. The second had 2,000 rows from `row(at, None)` and
`div_components::PRESET`. Neither list was virtualized. The same
process counters and counting allocator ran on both revisions.

Each process rendered a first frame. The probe selected the third
`div` in document order, the second plain row or the avatar in the first
component row. It changed that element's
opacity between 0.25 and 0.70, changed its translation between (4, 1)
and (8, 1) CSS px, or scrolled the container between 123 and 36 CSS px.
Each step advanced the app clock by 16 ms and rendered to a bitmap. The
table reports the median of the last 31 of 35 steps per process, then
the median across six alternating process pairs. Memory is sampled
after the final bitmap is dropped. Both alternating RGBA frames matched
the parent byte for byte in every case.

| List | Change | Private MB before | After | Change | Frame ms before | After | Change |
| --- | --- | ---: | ---: | ---: | ---: | ---: | ---: |
| 5,000 plain | fade | 105.82 | 70.35 | -33.5% | 9.675 | 1.336 | -86.2% |
| 5,000 plain | move | 106.29 | 81.24 | -23.6% | 10.29 | 2.775 | -73.0% |
| 5,000 plain | scroll | 70.31 | 70.34 | +0.0% | 0.714 | 0.742 | +3.9% |
| 2,000 component | fade | 207.21 | 138.35 | -33.2% | 23.99 | 4.465 | -81.4% |
| 2,000 component | move | 212.32 | 145.70 | -31.4% | 24.76 | 7.208 | -70.9% |
| 2,000 component | scroll | 138.14 | 138.34 | +0.1% | 1.102 | 1.104 | +0.2% |

For a component list with an opacity change, the peak of live
allocations requested from Rust's allocator went from 196.9 to 133.3 MB.
After 35 frames it retained 129.8 MB, down from 162.4 MB. These bytes
overlap the working set in the table. The first frame requested the
same 129.7 MB on both builds.

Scrolling by itself kept the same Rust allocations. In a second run of
16 alternating process pairs just for scrolling, plain rows went from
0.749 to 0.757 ms and component rows from 1.090 to 1.099 ms. The small
increases in these samples warrant no scroll speedup claim. The
measured benefit here comes from the frames that refresh overflow.

### Repeated changes since the original baseline

The following numbers include both this change and the earlier
[software frame work](2026-12-31-software-frame.md). Compared with
`23051844`, the component list needed 23.3 million Rust allocation
requests instead of 50.1 million over 4,096 changes. Its private working
set after the last change fell from 79.7 to 66.9 MB. Median time fell
from 6.13 to 3.20 ms and p95 from 9.32 to 5.99 ms.

The probe used 500 component rows and two alternating process pairs.
It cycled through a new inline style, opacity, translation and scrolling,
read the changed element's client rectangles and drew a bitmap. All
288 sampled pixel fingerprints and rectangle lists matched in each run.
Every 64th frame stayed unchanged while the probe held it through seven
more updates. A 1,200-row plain list passed the same checks.

Two more pairs ran 32 app lifetimes in one process, with 64 changes
per lifetime. After dropping each app the live Rust allocation total
returned to the same value each time on each build. The median private
working set after teardown for cycles 25–32 went from 66.3 to 48.2 MB
for component rows and 32.4 to 21.5 MB for plain rows. These samples
include process caches and memory still resident after deallocation.

## Checks

Before the branch comparison a temporary unit test ran both versions of
the refresh on 320 trees with 32 updates each. Each tree had four branches
with three leaves per branch, a layout helper, sticky offsets and, in half
the trees, a viewport scrollport. The test varied overflow, perspective,
scale and translation, including 3D translation. It alternated shared and
private trees. All 10,240 updates matched in each fragment's transform,
scroll area and viewport and all three update flags. Of these, 7,646
changed a range or transform and 6,193 requested layout. The two counts
overlap. The branch keeps smaller regression tests of shared paths and
viewport changes.

On Windows ARM64 the release tests for the six engine crates passed
9,022 cases in 228 test binaries. Five tests need Linux font oracles
and two are opt-in observations requiring fresh output directories.
These seven were marked ignored.
A focused run of the libraries and six rendering test targets also passed
2,223 cases with 4 ignored. These runs overlap. The headless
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

```text
cargo test --locked --release --no-fail-fast -p div-engine -p div-layout -p div-style -p div-paint -p div-dom -p div-compositor --features div-compositor/vulkan --tests
cargo test --locked --release -p divui --features startup-timing --test rest_pages
cargo test --locked --release -p divui --features startup-timing --test rest_memory -- --measure --seven
cargo run --locked --release -p components-gallery -- --frame-times --check
cargo build --locked --release -p div-ffi --features div-compositor/vulkan
python tools/ffi/verify_abi.py --library out/cargo-lean/release/div_ffi.dll
python tools/release/build_v02_linux.py --verify-source
python tools/accountability/audit.py --repository-only
python tools/licensing/generate_notices.py --check
```

The release source, repository-only audit, notice, formatting and diff
checks passed. Clippy reported no warnings on changed lines. The Windows
runs used the ARM64 Vulkan Skia archive and a 4 MiB Rust test stack.

The image comparison checks for changes relative to Div on this host.
It does not establish Chromium parity, GPU performance or release
qualification.

## Sources

Original work in Div's retained layout and tests. No new dependencies.
