# Repeated rows and retained layout, 1 January 2027

## What changes

A row with an avatar, two labels and a value contains several
elements. Every element needs identity and a place in the tree.
Only some elements carry presentation hints, pseudo-element styles
or animation state. In `crates/div-engine/src/lib.rs`, a slot
now acquires that storage when it is first written. Recycling a
slot releases the storage and resets its flags. A replaced element
can also need a copy of its natural size before zoom. In
`crates/div-dom/src/tree.rs` only that case allocates the copy.

### Layout

A flex or grid item can have several valid layout results at once.
`crates/div-layout/src/retained/compact.rs` separates the geometry
of an ordinary box from the identity of its node and its children.
A cache hit reconstructs a normal fragment. A result that needs
other fields keeps its whole fragment. A conservative comparison
of the two most recent layouts can also share a single line or
shaped run of the same node. The shape, contents, source, baseline,
position, style and geometry checks guard that sharing. Different
line widths can still share a run when the run matches exactly.
The pass releases its candidate tables when layout finishes.

The cache keeps shared keys for equal layout constraints. A hash
collision can miss a chance to share. It cannot authorize reuse.
`FragmentChildren` reuses the shared empty list when collecting a
vector with no reserved space. The public fragment fields and
constructors are unchanged.

### Attaching elements

In `crates/div-engine/src/`, the common parent check walks one
chain. It still checks registrations and rejects a cycle. A tree
with generated scroll buttons keeps the more general walk. In
`forms.rs`, a tree with no controls or associations can skip the
radio walk. Otherwise siblings keep their original visitation
order, including when two checked inputs enter the same group.

`rule_cascade.rs` visits the indexed selector buckets in order.
Several matching selectors can belong to one rule. The cascade
still uses the highest matching specificity. Generated boxes need
the existence of a match and still check the other candidates for
errors. In `authored_source.rs` a typed assignment can reuse
validation of a still-live value for the same property. A new
property or value gets its own check. The style event queue in
`css_animations.rs` distinguishes a queued descendant from one
already visited and clears membership on an error.

### Text

`crates/div-layout/src/inline/items_builder.rs` and
`crates/div-text/src/bidi/paragraph.rs` recognize printable ASCII
in a left-to-right paragraph. Other text, including explicit bidi
controls, retains paragraph analysis. A single unchanged item
can keep its original byte ranges. Shaping in
`crates/div-text/src/shaping/shaper.rs` keeps the glyph, position
and advance buffers and zeroes only advances for bidi controls.
Tests compare printable pairs with paragraph analysis and exercise
right-to-left text, neighboring tags and separators.

## What was measured

I measured the following workloads in release mode on Windows
ARM64 before integration. The comparison started at `c2ace9c386`
or its documentation-only successor `5c93a1378a`. I tested the row
changes on that base. The production edits here match that experiment.
A later guard on an emoji fixture in the shaper test stays in place.
The test results for this branch follow the earlier measurements.

Every pair ran in fresh processes and the order alternated.
Times and sizes are medians of process results. A negative
percentage means a decrease. MB are decimal.

## Time to the first frame

The timer ran from the start of mounting through drawing
the first software bitmap. The release binaries had no allocation
counter. Each case used 12 pairs. The window was 1,000 × 800 at
100% scale. In one pair per case the probe saved a PNG and the
layout geometry. Both files matched for all four cases.

| Rows | Before ms | After ms | Change | Faster pairs |
| --- | ---: | ---: | ---: | ---: |
| 5,000 basic | 129.75 | 101.50 | -21.8% | 12 / 12 |
| 5,000 styled | 152.96 | 114.18 | -25.4% | 12 / 12 |
| 2,000 rich | 282.33 | 231.19 | -18.1% | 12 / 12 |
| 2,000 components | 346.72 | 295.79 | -14.7% | 12 / 12 |

## Storage and subsequent frames

In six more pairs per case a counting allocator recorded
the bytes live at the first bitmap, the maximum to that point and
the number of allocation requests, including reallocations.
Private memory is the private working set of the process. Every
cell gives the original value and then the new value. The two
rich lists use the same row structure. The components case also
loads the component preset.

| Rows | Live MB | Private MB | Peak live MB | Requests in millions |
| --- | ---: | ---: | ---: | ---: |
| 5,000 basic | 30.38 → 24.91 (-18.0%) | 37.27 → 31.68 (-15.0%) | 31.12 → 25.65 (-17.6%) | 0.922 → 0.542 (-41.2%) |
| 5,000 styled | 30.38 → 24.91 (-18.0%) | 37.29 → 31.99 (-14.2%) | 31.12 → 25.64 (-17.6%) | 1.042 → 0.582 (-44.1%) |
| 2,000 rich | 57.06 → 38.28 (-32.9%) | 68.75 → 50.04 (-27.2%) | 60.68 → 41.89 (-31.0%) | 1.940 → 1.226 (-36.8%) |
| 2,000 components | 58.59 → 39.80 (-32.1%) | 70.83 → 51.95 (-26.7%) | 62.20 → 43.41 (-30.2%) | 2.143 → 1.301 (-39.3%) |

### Scrolling

Each run drew 272 frames at 1,000 × 800 logical pixels, alternating
scroll offsets of 123 and 36. Times include updating and drawing
the software bitmap. The last 255 frames contribute to the median
and p95 in each process. We repeated the two 2,000-row cases at
100% scale with eight more pairs. Initial and scrolled bitmaps
and geometry agreed on the captured pair in every case.

| Rows | Scale | Pairs | Median ms | p95 ms |
| --- | ---: | ---: | ---: | ---: |
| 5,000 basic | 100% | 6 | 0.559 → 0.577 (+3.2%) | 1.026 → 1.174 (+14.4%) |
| 5,000 styled | 100% | 6 | 0.779 → 0.789 (+1.3%) | 1.373 → 1.500 (+9.3%) |
| 2,000 components | 100% | 6 | 0.938 → 0.970 (+3.3%) | 1.856 → 2.028 (+9.3%) |
| 5,000 basic | 150% | 6 | 0.727 → 0.748 (+2.9%) | 1.304 → 1.374 (+5.4%) |
| 5,000 styled | 150% | 6 | 1.224 → 1.228 (+0.3%) | 2.208 → 2.395 (+8.5%) |
| 2,000 components | 150% | 6 | 1.211 → 1.277 (+5.5%) | 2.101 → 2.336 (+11.2%) |
| 2,000 rich | 100% | 8 | 0.942 → 0.965 (+2.4%) | 2.011 → 2.092 (+4.1%) |
| 2,000 components | 100% | 8 | 0.939 → 0.964 (+2.7%) | 1.890 → 2.102 (+11.2%) |

The memory improvement comes with a small cost in steady scrolling.
On the repeated components run the median rose by about 25 µs and
p95 by 212 µs. The first frame and retained storage matter most for
a list that stays mounted. This change does not require an app to
choose a different list type.

### Other workloads

Six pairs of ordinary binaries ran 10,000 interactions each after
50,000 warmups. Interactions per second went from
8,264.6 → 8,335.3 (+0.9%). Input to the completed
bitmap at p95 in ms was 0.2110 → 0.1995 (-5.5%).
The animation rate with 100 simultaneous animations in frames per
second was 728.4 → 706.4 (-3.0%).
These probes ran headless. All unchanged-frame checks passed
and no owned objects leaked.

Four pairs of gallery runs used a counting allocator. All 753 frame
fingerprints matched. Allocation counts are for the interval since
the preceding measurement, including stages omitted from this table.

| Stage | Live MB before | After | Change | Private MB before | After | Change | Allocations before | After | Change |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| mounted | 26.95 | 25.34 | -6.0% | 45.71 | 43.06 | -5.8% | 1,607,446 | 1,357,552 | -15.5% |
| hover | 34.29 | 32.67 | -4.7% | 54.66 | 55.21 | +1.0% | 729,368 | 675,330 | -7.4% |
| open a menu (6/6) | 31.57 | 29.97 | -5.1% | 63.07 | 61.90 | -1.9% | 1,663,285 | 1,396,824 | -16.0% |
| drag the window's size | 38.77 | 36.75 | -5.2% | 63.74 | 60.88 | -4.5% | 11,115,621 | 9,401,336 | -15.4% |
| scroll 40px | 38.73 | 36.74 | -5.1% | 62.78 | 59.80 | -4.7% | 833,534 | 749,598 | -10.1% |
| released | 1.37 | 1.37 | -0.3% | 63.79 | 60.88 | -4.6% | 37,096 | 34,839 | -6.1% |

## Checks on the earlier builds

On Windows ARM64 the release tests for the six engine crates passed
9,084 cases in 228 test binaries. 7 cases were marked ignored.
A focused run of the libraries and six rendering test targets also passed
2,283 cases with 4 ignored. These runs overlap. The headless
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

The text tests passed 1,203 cases with one ignored. A separate
offscreen check compared a retained and culled scene with a new
compositor drawing all layers. All 30,720 comparisons matched,
including 13,769 after scrolling.

```text
cargo test --locked --release -p div-text --lib --tests --no-fail-fast
```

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

## Verification on this branch

I tested the changes on `88e7c0512a` using Windows ARM64, the
Vulkan Skia archive and a 4 MiB Rust test stack. The six engine
crates passed 9,088 tests in 228 binaries, with 7
ignored. The overlapping focused run passed 2,287 tests with
4 ignored. Clippy had no findings on changed lines.

The four print cases passed. With `DIV_REST_COMPARE` set to the
pages from `23051844`, all 93 component pages matched. The gallery
checked 60 frames for each of 11 interactions. A local comparison
of retained and fresh software frames matched all 30,720 frames,
including 13,769 that reused scrolled pixels.

The [software frame procedure](2026-12-31-software-frame.md) ran
under the census lock. At four profiles, 5,932 expanded-v36 cases
and 1,124 additional Grid and dialog cases gave the same 28,224
RGBA and PNG digest pairs as `23051844`. The SHA-256 of the
sorted manifest was `55e6f51ae741c248cb7388e2156ad3cc22652ee1d44b08e44c12e22a284e6a6f`.

All 13 NVIDIA Vulkan and Windows compositor tests passed. In a
separate local check, all 680 retained readbacks matched fresh
Vulkan draws, and all sequence hashes matched the
[scrolling comparison](2026-12-31-scroll-damage.md). The known
differences between software and Vulkan on the compositor probe
remain. At 100% and 150%, the rounded case differs in 70 and 121
pixels, and the text case in 1,965 and 1,484 pixels. I checked all
18 difference records against the original comparison, including
those for the unadjusted native controls and thumb strips. They
matched exactly.

```text
cargo test --locked --release --no-fail-fast -p div-engine -p div-layout -p div-style -p div-paint -p div-dom -p div-compositor --features div-compositor/vulkan --tests
cargo test --locked --release -p divui --features startup-timing --test print_oracle --test rest_pages -- --nocapture
cargo build --locked --release -p div-compositor -p components-gallery --features div-compositor/vulkan
out/cargo-lean/release/components-gallery.exe --frame-times --check
cargo test --locked --release -p div-compositor --features vulkan-win32-test --lib -- gpu::tests:: private_desktop:: --nocapture --test-threads=1
cargo clippy --locked --release -p div-style -p div-dom -p div-layout -p div-paint -p div-engine -p div-compositor --features div-compositor/vulkan --lib --tests
python tools/release/build_v02_linux.py --verify-source
python tools/accountability/audit.py --repository-only
python tools/licensing/generate_notices.py --check
```

The source and frozen ABI checks, repository audit and notices
check passed. These local comparisons do not establish renderer
or release qualification.

The separate text run passed 1,203 tests with
1 ignored. The native ABI check verified 165 symbols
and ran 41 C and 35 C++ examples.

```text
cargo test --locked --release -p div-text --lib --tests --no-fail-fast
cargo build --locked --release -p div-ffi --features div-compositor/vulkan
python tools/ffi/verify_abi.py --library out/cargo-lean/release/div_ffi.dll
```

## Sources

Original changes and tests in Div. No new dependencies or upstream code.
