# Native document setup and storage, 31 December 2026

## Document tree

The viewport of a native document can have thousands of direct children
and no HTML element. `Document::document_element` walked all of them on
every call, even if the last call had already established that there was
no HTML child. Constructing the tree and updating its styles could take
quadratic time.

In `crates/div-dom/src/tree.rs` the document remembers the first HTML
child, including a known absence. Attaching or detaching a direct HTML
child invalidates this answer. So does giving out mutable access to the
root or any direct child, or installing a copied record there. A new
detached child, a grandchild, or a newly attached non-HTML child cannot
change the answer. The next query after invalidation walks the actual
links again. The cache stores no pointer into the growable array.

In `layout_changes.rs` a small document still grows one vector. When
it fills a page of 1,024 nodes, the next insertion keeps that page in
place and starts a new one. An ID selects a page and a slot in that
page. The same ID works for the layout journal, sibling links and
reused nodes. Cloning copies the records without placing a page-sized
array on the stack. On this host each node still occupies 384 bytes.
At 20,000 children and a root, the last page has 479 spare slots,
compared with 12,767 at the end of the old vector.

In `attributes.rs` the first attribute reserves two entries. Additional
entries grow the vector as usual. Names keep just their UTF-8 bytes and
length. Replacing or removing a value still returns the original string.
A separate CSS-pixel style, when needed at display scale, is already a
shared handle. Storing it directly saves one allocation per such node.

## Measurements

The candidate is `90bf025c93`. The comparison binaries came from
`c649d0847f` and `1f4d6510`, which have the same engine code as
the parent `4234f72c38`. Both sides used the same Rust 1.101.0 release settings,
Skia archive and Windows ARM64 host. The benchmark processes ran in
alternating order. The tables use medians and decimal MB. Private memory
means the process's resident private working set. Live Rust bytes are
the sum of requested sizes still allocated through the Rust allocator.
They overlap the process measurements.

### Native siblings

The local `frame_cost` example created a block viewport with vertical
scrolling at 1000 × 800 and scale 1. Each direct child was a 960 × 32
block with an alternating background and a text child containing
“Selection, text and layout”. Setup includes creating and styling the
rows. The next column times the first `Engine::scene` call, including
layout and paint recording. The last column times changing the viewport
background, building a scene and drawing it in software. The first
bitmap at each size matched the parent byte for byte.

Each process changed the second row's background 15 times, then the
viewport's background 15 times, then alternated the vertical offset
between 26 and 0 for 15 frames. Each measurement of a repeated change
uses the last 11 frames. Four pairs of processes ran at each size.

| Rows | Setup ms before | After | First scene ms before | After | Background frame ms before | After |
| ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| 1,200 | 147.17 | 23.31 | 134.31 | 28.36 | 51.05 | 3.32 |
| 2,500 | 588.67 | 45.79 | 509.33 | 56.77 | 206.34 | 7.01 |
| 5,000 | 2,199.07 | 91.34 | 1,873.75 | 108.76 | 806.44 | 14.48 |

For 5,000 rows the median second-row frame went from
2.362 to 0.785 ms and scrolling from
2.573 to 1.147 ms. Private memory **increased** from
72.33 to 92.37 MB immediately after the 45 changes.
The faster build reached that point much earlier.

Two more process pairs continued for 750 scrolls at 16 ms intervals.
Just after the 45 changes, private memory went from
71.62 to 92.35 MB while live Rust allocations
fell from 69.45 to 67.09 MB. After 125 more frames
the private readings were 70.98 and 69.18 MB. After 750 they were
71.10 and 69.21 MB. Live Rust allocations at the end were
69.45 and 67.09 MB. The seven sampled frame digests per process
agreed.

### Node capacity and attributes

A separate `root_check` example built a document of 32,767 direct
children in each of six pairs of processes. It measured live Rust bytes
after 16,383, 16,384, 20,000, 24,576 and 32,767 children. The root takes
one more slot. An attribute meant a class, then a distinct ID, then a
numeric data attribute. The image case gave every node 96 × 64 intrinsic
dimensions at 150% zoom without a decoded image. The last pass verified
the node count, attribute counts, ID values and scaled widths.

| Per node | MB for 20,000 before | After | Change | MB for 32,767 before | After | Change |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| No attributes | 12.63 | 7.91 | -37.4% | 12.63 | 12.63 | +0.0% |
| Class | 17.91 | 10.31 | -42.4% | 21.28 | 16.56 | -22.2% |
| Class and ID | 18.19 | 10.59 | -41.8% | 21.79 | 17.07 | -21.7% |
| Three attributes | 18.47 | 13.11 | -29.0% | 22.25 | 21.20 | -4.7% |
| Zoomed images | 12.81 | 7.93 | -38.1% | 12.91 | 12.65 | -2.0% |

The largest savings are just after a capacity boundary. An arena
with no attributes and 32,768 occupied slots already fit the old
allocation exactly. Inserting a third attribute can now grow the vector.
For 32,767 children, that case took 23.72 to 24.59 ms.
Zoomed images took 91.58 to 95.60 ms.

A repeat with 30 more pairs per case measured
19.55 to 17.24 ms for a class and ID,
24.44 to 25.01 ms for three attributes and
96.86 to 93.76 ms for zoomed images.
All the live Rust byte counts in the table reproduced.

### Component and small pages

The scroll test used a 1,000 × 800 logical viewport. The basic and
styled lists used three and seven declarations per row respectively.
The component version used the existing list benchmark with the
component preset. Each process drew the first bitmap, then alternated
scroll offsets 123 and 36 for 272 frames. The table shows the median
across six process pairs for each scale. Each process reported live
Rust bytes with the first bitmap, then its median and 95th percentile
for the last 255 frames including update and raster.

| Rows | Scale | Live Rust MB before | After | Median ms before | After | p95 ms before | After |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| 5,000 basic | 100% | 66.69 | 64.33 | 0.765 | 0.795 | 1.601 | 1.725 |
| 5,000 styled | 100% | 81.41 | 79.05 | 0.819 | 0.841 | 1.554 | 1.667 |
| 2,000 components | 100% | 129.69 | 123.25 | 1.089 | 1.084 | 2.224 | 2.130 |
| 5,000 basic | 150% | 70.82 | 68.38 | 1.186 | 1.233 | 2.503 | 2.386 |
| 5,000 styled | 150% | 85.54 | 83.10 | 1.377 | 1.465 | 2.737 | 2.934 |
| 2,000 components | 150% | 134.19 | 127.58 | 1.638 | 1.612 | 3.216 | 3.139 |

In a separate set of six short pairs at scale 1, the first private
working set changed from 70.10 to 73.86 MB for basic
rows, 89.09 to 89.78 MB for styled rows and
137.28 to 136.07 MB for component rows. For each list,
before and after scrolling, PNGs and client rectangles matched. Short
pairs at 125%, 150% and 200% on basic and component rows also matched.
In the longer test the basic and styled rows scrolled 3–6% more slowly
at the median. The component lists took 0–2% less time.

For the headless `v02_perf` opacity interactions, six process pairs ran
50,000 warm-ups and sampled every one of 10,000 subsequent interactions
in each process. Throughput went from 4,698 to 8,212
interactions per second and p95 from 0.3720 to 0.2155 ms.
The separate 100-animation test went from
428.8 to 486.3 frames per second.
The unchanged-frame and owned-object checks passed. These are headless
timings and exclude monitor presentation.

## Verification

The document tests exercise repeated queries, ordering, raw tag edits,
growth across a page boundary, tracking changes on both sides of it,
copies, releasing and reusing a node, and changes to intrinsic size across
zoom and cloning. The example also checked a direct child scan against
`document_element` and `body_element` after each of 524,288 seeded edits,
including 58,175 reused entries and 2,048 saved copies. The first HTML
child was present after 396,972 edits. Both builds agreed with the fresh
scans throughout.

A separate deterministic sequence made 20,480 edits across 40 nodes
at five display scales. At 2,560 checkpoints, digests covering software
pixels, computed values and dropped declarations matched the parent.
The sequence started 1,110 effects.

On Windows ARM64 the release tests for the six engine crates passed
9,026 cases in 228 test binaries. Five marked tests require Linux font
oracles and two are opt-in observations. Those seven were ignored.
A focused run of the libraries and six rendering test targets also passed
2,227 cases with 4 ignored. These runs overlap. The headless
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

The engine tests and image comparisons ran on the same source files
before the CLI and native build updates in #247. After applying these
files to `4234f72c38`, I rebuilt the native library and repeated the
symbol and C and C++ checks, the release source check, the repository
audit and the notice check. They passed again.

The 73 `div-dom` library tests also passed with the default thread
stack after clearing `RUST_MIN_STACK` and running its release test
binary separately.

The local comparison detects differences from Div on this host. It
does not establish Chrome parity, GPU performance or release qualification.

## Sources

Original work in the Div document, its tests and measurement probes.
No new dependencies.
