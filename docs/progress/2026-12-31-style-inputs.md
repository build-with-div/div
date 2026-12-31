# Retained style inputs, 31 December 2026

## What takes space

A node can have inline declarations, HTML hints, four sets of pseudo
styles, and the properties of effects it is animating. Each node used
to reserve space for all of these even if it had none. A write copied
the old declarations for rollback. Growing the copy to append the new
value could reserve room for twice the number of entries, including
ones that the new declaration replaced.

In `crates/div-engine/src/lib.rs`, a node keeps the pseudo styles and
the set of animation properties only when it uses them. A cloned
subtree shares them until either copy changes. Absent declarations use
the empty block. The declaration store in `rule_cascade/reuse.rs` checks
the full ordered block, including custom properties and the fields
each shorthand still owns. A collision in the lookup table can only
cost a hit. The table holds at most 512 weak references. The separate
index of parsed style attributes keeps at most 128 exact source strings
of up to 1,024 bytes each. Matching the entire text preserves the
diagnostics for dropped declarations. Editing one parsed attribute
leaves other nodes using that text alone.

In `crates/div-style/src/authored_style.rs` the engine can prepare a
validated change in a single reservation. It copies the earlier
contributions that still own a field and keeps the original source
units. The original block is still available if the cascade rejects
the change. No-op edits can stop before copying any inputs.

When applying a resolved value, the engine visits the fields still
owned by that declaration in canonical order. A full assignment of a
known type that cannot fail or touch any other field writes directly.
Partial shorthands, type conversions and properties with side effects
still use a temporary style. Tests compare the direct assignments with
the temporary path and check rollback on errors.

Longhands can also agree across blocks with different widths, colors
or other values. Each document remembers one weak reference per
property. The engine compares values before allocating a new one
and can keep the same immutable value when it folds declarations
together. Ownership of the longhand fields stays with each contribution.
If the result of the cascade equals its inline input, the base reads
the input directly.

A direct renderer snapshot can share its storage with an equal source.
Whether it inherits is still part of the key. An explicit declaration
on a snapshot can refer to the parent, even when the snapshot's other
values are frozen. For an animated target the shared result stops
before sampling effects. Each target applies its own effects and keeps
its own underlying values for cancellation.

Resolving a style borrows unchanged declarations and avoids detaching
the computed fields when the font size, font basis and empty custom
property map are already correct. The font size check compares the
floating point bits.

Pseudo-element results refer to the base that produced them. Once a
base leaves the cache, the lookup can no longer find those results.
Eviction and replacement now release them at the same time. The cache
of transitions between pairs of styles keeps up to 64 entries so that
a series of distinct changes retains fewer complete snapshots.

## When a layout retires

The layout journal used to save a copy of each retired node, including
its styles, as the engine gave its slot back. In
`crates/div-dom/src/layout_changes.rs`, a leaf that was already detached
at the start of the journal can be treated like a new slot on reuse.
The journal still keeps earlier snapshots, including a parent link from
before a move. The engine waits until the replacement layout is ready
before releasing any entries the old layout could name.

After that batch, the document prunes its style table if it holds more
than two entries per live node and more than 64 entries in total.
It only has to visit the root if that is all that remains. When at least
64 nodes have gone and the batch is at least as large as the surviving
handle map, `crates/div-engine/src/removed_nodes.rs` also lets go of the
previous cascade results. Live nodes keep their own values. This moves
some cleanup into the removal frame, including on pages that stay idle.

## Measurements

This compares the engine at `90bf025c93` with `6283211736`. The
test worktree started at `f775db4625`. The parent on main was
`5ed64e0eb8`. The engine sources on those three base revisions
were identical. The working files for the change matched the measured
versions byte for byte.

The release probes ran on Windows ARM64 with Rust 1.101.0 and the
same Skia archive. Each pair alternated which version ran first.
Tables show medians. MB are decimal. Live bytes count the outstanding
sizes requested from the Rust allocator. Private memory is the
Windows private working set of the process. The two measurements
overlap. Only the latter includes resident native memory and allocator
slack.

The declarations probe created 4,096 rows, then changed every width
three times. Each group used one width for all rows or a distinct width
for each row. Live and private bytes are from the first change. Frame
time includes setting the widths, updating the scene and drawing. The
probe checked all 16,384 widths per process, and compared the pixel,
style and geometry fingerprints across builds. There were six pairs.

The timings use ordinary application targets. The engine's Cargo
examples enable `check-retained-layout` for testing. The timing builds
use the same probe sources as binary targets, so the test's second
layout and fragment comparison stay outside these times. Both versions
still run their full correctness checks separately.

### Changing styles

| Rows | Live MB before | After | Change | Private MB before | After | Change | Frame ms before | After | Change |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| 4,096 typed, one width | 37.04 | 22.42 | -39.5% | 62.21 | 37.65 | -39.5% | 29.43 | 28.35 | -3.7% |
| 4,096 typed, distinct widths | 61.01 | 49.12 | -19.5% | 91.69 | 69.66 | -24.0% | 71.68 | 51.67 | -27.9% |
| 4,096 attribute, one width | 32.39 | 23.15 | -28.5% | 49.15 | 39.12 | -20.4% | 108.35 | 79.62 | -26.5% |
| 4,096 attribute, distinct widths | 56.18 | 50.14 | -10.8% | 78.32 | 71.54 | -8.7% | 157.80 | 138.03 | -12.5% |
| 4,096 native, one width | 48.43 | 22.42 | -53.7% | 64.10 | 37.73 | -41.1% | 34.91 | 27.93 | -20.0% |
| 4,096 native, distinct widths | 72.12 | 46.17 | -36.0% | 88.33 | 62.75 | -29.0% | 42.34 | 36.93 | -12.8% |

Frame times fell by 3.7% to 27.9% across these six cases. Each
process also timed the width setters alone. The largest relative
saving there came from changing distinct typed widths. Each row
still owns its own width. Other fields can share their values.

| Input | Set one width on all rows, ms | Set distinct widths, ms |
| --- | ---: | ---: |
| Typed | 9.92 → 8.80 | 46.31 → 26.49 |
| Style attribute | 86.92 → 58.59 | 132.65 → 114.26 |
| Native | 13.41 → 8.81 | 15.70 → 13.07 |

The largest reduction in live bytes came from sharing identical native
styles. Repeated attribute text used 1,480,708 → 514,153
allocation and reallocation calls through the last edit. The same
count for distinct attributes was 1,894,486 → 1,697,891.

For an interaction check I ran 18 process pairs using the engine's
`crates/div-engine/examples/v02_perf.rs` as an ordinary binary, sampling
latency for all 10,000 measured interactions. The median rate went
from 8,475 to 8,369 interactions per second and p95 from
0.1825 to 0.1870 ms. The 100-animation test went from
520 to 733 frames per second. These are headless software
throughput measures. They do not measure screen refresh or input latency
through a window manager.

A single opacity change was a small regression. Throughput fell by
1.25% and was lower in 16 of 18 pairs. The initial six pairs put
p95 at 0.159 → 0.181 ms. The next 12 pairs put it at 0.187 ms
on both builds. The process p95s ranged from 0.128 to 0.252 ms
before and from 0.138 to 0.254 ms afterwards. The 100-animation
case improved in all 18 pairs.

The list medians below changed by less than 0.06 ms. Tail times moved
in both directions. At 100% scale the styled list's p95 rose by 0.133 ms.
At 150% the component list's p95 rose by 0.079 ms. In a separate
2,000-row test each row had a fixed height, padding, hidden overflow,
a 1 px horizontal translation and a bottom border. Four process pairs
ran 35 changes apiece for each operation. The live allocation after
drawing fell from 29.67 to 21.57 MB. A fade went from 12.65 to 12.40 ms.
Moving a row took 13.75 ms, up from 13.25 ms. Scrolling took 17.48 ms,
up from 16.60 ms. The last two images matched for each operation.

In the counting build the component gallery's peak live allocation
fell from 105.68 to 61.57 MB. Over the full sequence allocation and
reallocation calls fell from 67.36 million to 59.05 million. After
teardown, Rust still had about 1.38 MB live in both versions. The
process private working set at that point fell from 116.08 to 71.41 MB.

The gallery also timed each action for 60 frames. The median across
processes of each process's median fell in all 11 interactions. The
largest change was dragging the window's size, from 107.40 to 77.55 ms.
Scrolling the long list by 40 pixels went from 28.91 to 26.49 ms. These
times include the measurement overhead in both versions.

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
| 8,192 plain | 49.09 → 43.96 | 22.65 → 13.82 | 69.13 → 66.33 | 61.21 → 58.23 |
| 2,048 with text | 33.05 → 30.48 | 16.43 → 11.17 | 49.13 → 46.47 | 49.18 → 46.52 |
| 4,096 distinct styles | 76.16 → 54.24 | 38.39 → 7.97 | 96.83 → 64.83 | 96.83 → 63.58 |
| 2,048 clipped and rotated | 41.48 → 38.92 | 16.22 → 10.97 | 63.72 → 61.13 | 63.76 → 61.19 |

| Rows | Mount and scroll, ms | Remove and draw once, ms | After dropping both, live MB |
| --- |  ---: | ---: | ---: |
| 8,192 plain | 76.28 → 78.12 | 13.50 → 10.68 | 0.03 → 0.03 |
| 2,048 with text | 61.61 → 66.53 | 9.10 → 8.65 | 0.03 → 0.03 |
| 4,096 distinct styles | 326.80 → 194.91 | 9.11 → 9.98 | 0.03 → 0.03 |
| 2,048 clipped and rotated | 118.72 → 121.88 | 13.33 → 10.88 | 0.10 → 0.10 |

The allocator can keep freed blocks. Live bytes show what Rust still
owns. A reduction in live bytes need not reduce the private working set
by the same amount.

Mounting and scrolling the list with distinct styles took 132 ms
less, while removing it and drawing the empty page took 0.87 ms
longer. The other three lists took 2.4% to 8.0% longer to mount
and scroll. Their removal times fell by 5.0% to 20.9%.

We also ran 8 pairs of processes with 12 cycles each for the 2,048
clipped and rotated rows. After the last empty frame, Rust held
16.22 → 10.97 MB (-32.4%) and the private working set was
58.14 → 56.52 MB (-2.8%).

### Lists

A 1,000 × 800 logical viewport scrolled between offsets 123 and 36
for 272 frames. The basic and styled lists use three and seven
declarations per row. The component version uses the existing list
benchmark with its preset. Six process pairs ran each case. The table
shows live bytes after the first drawing and the median and p95 of the
last 255 frames per process. The four captured outputs per case matched.

| Rows | Scale | Live Rust MB before | After | Median ms before | After | p95 ms before | After |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| 5,000 basic | 100% | 64.33 | 44.47 | 0.771 | 0.750 | 1.489 | 1.535 |
| 5,000 styled | 100% | 79.05 | 44.47 | 0.860 | 0.856 | 1.692 | 1.825 |
| 2,000 components | 100% | 123.25 | 109.53 | 1.106 | 1.048 | 2.285 | 2.173 |
| 5,000 basic | 150% | 68.38 | 48.52 | 1.229 | 1.211 | 2.502 | 2.367 |
| 5,000 styled | 150% | 83.10 | 48.52 | 1.441 | 1.429 | 2.790 | 2.776 |
| 2,000 components | 150% | 127.58 | 113.87 | 1.609 | 1.560 | 3.078 | 3.157 |

### Component gallery

A separate counting build measured 11 gallery interactions in four
pairs of processes. All 753 frame fingerprints matched. The allocation
column counts Rust allocation and reallocation calls since the preceding
reading in the full run. These are selected stages. Released means the
app was dropped while the process and its caches were still alive.

| Stage | Live MB before | After | Change | Private MB before | After | Change | Allocations before | After | Change |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| mounted | 63.29 | 36.35 | -42.6% | 92.81 | 57.43 | -38.1% | 1,867,787 | 1,625,145 | -13.0% |
| before hover | 71.23 | 43.57 | -38.8% | 104.55 | 69.87 | -33.2% | 247,857 | 234,607 | -5.3% |
| open a menu (6/6) | 79.00 | 41.90 | -47.0% | 126.99 | 78.02 | -38.6% | 2,938,358 | 2,514,567 | -14.4% |
| drag the window's size | 82.23 | 54.07 | -34.2% | 119.06 | 81.73 | -31.4% | 16,616,706 | 12,843,472 | -22.7% |
| scroll 40px | 82.12 | 53.95 | -34.3% | 115.80 | 79.55 | -31.3% | 2,194,711 | 2,046,254 | -6.8% |
| released | 1.38 | 1.37 | -0.0% | 116.08 | 71.41 | -38.5% | 41,217 | 37,618 | -8.7% |

## Correctness

The unit tests cover a shorthand that loses one longhand, rollback
copies and no-ops, attribute diagnostics, detaching edits, expired
references, different inheritance policies for identical sources,
independent animation and cancellation on equal bases, and release
and reuse of detached slots while a sibling moves between parents.

A deterministic sequence changed 40 nodes at five display scales.
All 2,560 checkpoints matched across 20,480 edits, including 1,110
animation starts. The fingerprints cover software pixels, computed
values and dropped declarations.

On Windows ARM64 the release tests for the six engine crates passed
9,043 cases in 228 test binaries. 7 cases were marked ignored.
A focused run of the libraries and six rendering test targets also passed
2,244 cases with 4 ignored. These runs overlap. The headless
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

These tests and the comparison with earlier Div output do not establish
browser parity, GPU performance or release qualification.

## Sources

Original work in the DOM, style and engine crates and the local probes.
No new dependencies.
