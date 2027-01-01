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

I compared `88e7c0512a` with the changes in this pull request
on that base. The earlier trial also changed font fallback.
The provenance check objected to changes in that file. I restored
`crates/div-text/src/font/fallback.rs` to its original contents and
ran the measurements and checks below again. The numbers here
exclude the earlier version.

The two Windows ARM64 builds use release mode and the same list
fixtures from `crates/div-components/benches/list_costs/rows.rs`.
Only the components case loads the component preset. Every pair
ran in fresh processes. The launch order alternated. Values are
medians of process results. Each cell shows before and after.
MB are decimal.

### Time to the first bitmap

The timer ran from mounting through drawing the software bitmap.
The ordinary release binaries had no allocation counter. The
viewport was 1,000 × 800 at 100% scale. For each list, one pair
saved a PNG and the layout geometry. Both files matched.

| Rows | First bitmap in ms | Faster pairs |
| --- | ---: | ---: |
| 5,000 basic | 121.33 → 94.31 (-22.3%) | 12 / 12 |
| 5,000 styled | 143.84 → 102.13 (-29.0%) | 12 / 12 |
| 2,000 rich | 254.36 → 214.82 (-15.5%) | 12 / 12 |
| 2,000 components | 319.77 → 280.17 (-12.4%) | 12 / 12 |

### Storage at the first bitmap

Six more pairs per case used a Rust counting allocator. Private
memory is the resident private working set. Peak is the high-water
mark of live Rust bytes. The count includes reallocations.

| Rows | Live MB | Private MB | Peak MB | Requests in millions |
| --- | ---: | ---: | ---: | ---: |
| 5,000 basic | 30.38 → 24.91 (-18.0%) | 37.18 → 31.76 (-14.6%) | 31.12 → 25.65 (-17.6%) | 0.922 → 0.572 (-38.0%) |
| 5,000 styled | 30.38 → 24.91 (-18.0%) | 37.35 → 32.01 (-14.3%) | 31.12 → 25.64 (-17.6%) | 1.042 → 0.612 (-41.3%) |
| 2,000 rich | 57.06 → 38.28 (-32.9%) | 68.85 → 49.92 (-27.5%) | 60.68 → 41.89 (-31.0%) | 1.940 → 1.314 (-32.3%) |
| 2,000 components | 58.59 → 39.80 (-32.1%) | 70.99 → 51.92 (-26.9%) | 62.20 → 43.41 (-30.2%) | 2.143 → 1.389 (-35.2%) |

### Scrolling

Each of eight pairs per case drew 272 frames at 1,000 × 800 logical
pixels, alternating offsets of 123 and 36. Times include updating
and drawing the software bitmap. The last 255 frames contribute to
the median and p95 in each process. Initial and scrolled bitmaps and
geometry agreed on the captured pair in every case.

| Rows | Scale | Median ms | p95 ms |
| --- | ---: | ---: | ---: |
| 5,000 basic | 100% | 0.538 → 0.550 (+2.4%) | 1.077 → 1.146 (+6.4%) |
| 5,000 styled | 100% | 0.730 → 0.740 (+1.5%) | 1.470 → 1.414 (-3.8%) |
| 2,000 rich | 100% | 0.894 → 0.912 (+2.1%) | 1.830 → 1.857 (+1.5%) |
| 2,000 components | 100% | 0.898 → 0.933 (+3.8%) | 1.865 → 1.778 (-4.7%) |
| 5,000 basic | 150% | 0.701 → 0.684 (-2.4%) | 1.345 → 1.573 (+17.0%) |
| 5,000 styled | 150% | 1.201 → 1.202 (+0.1%) | 2.386 → 2.347 (-1.7%) |
| 2,000 rich | 150% | 1.176 → 1.202 (+2.2%) | 2.439 → 2.351 (-3.6%) |
| 2,000 components | 150% | 1.216 → 1.226 (+0.8%) | 2.499 → 2.490 (-0.4%) |

These are local probes. They exercise the software compositor in
one process without the window event loop. They do not predict
time to present a frame or input latency on a desktop.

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
