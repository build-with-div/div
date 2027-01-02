# Style reuse and cache lifetime

1 January 2027

## Work on repeated styles

A list often uses the same few styles across thousands of nodes.
Preparing those styles repeatedly can be expensive even if the
document shares the final allocations. A long scroll also leaves
behind styles for rows that have left the document.

- `div-dom/src/shared_styles.rs` and `tree.rs` index the initial
  style for the current raster settings and the last few conversions
  to device pixels. A zoom hit requires the same style allocation
  and the same scale bits. Slot collisions only lose a hit.
  The index holds keys and is cleared on replacement and pruning.
  When a zoom or surface change resolves the entire document again,
  discard the old shared table before the walk.
- `div-engine/src/rule_cascade/reuse.rs` records the layout in
  which a base was last used. On a miss, a table of at least 48
  entries can discard stale bases and their pseudo styles. Four
  layouts separate scans, and the existing limit of 512 entries
  still covers a document without further layouts. A subsequent
  request recomputes an evicted base from the cascade inputs.
- `div-engine/src/authored_source.rs` keeps one pending change
  inline for a leaf. A subtree, generated scroll buttons and a
  root which controls rem lengths on detached elements still
  use the full walk. The engine finishes staging before publication.
- `div-style/src/animation.rs` skips a trial write for properties
  whose correctly typed values are always accepted. Tests compare
  these cases with the complete property check.

The regression tests also cover collisions, exact scale changes,
clipping, repeated edits to neighboring rows, detached roots and
the lifetime of both active and stale entries.

The first release run of
`fresh_styles_follow_the_current_surface_and_respect_initial_clipping`
found that styles from previous surfaces could occupy all four slots
for a CSS fingerprint. A new span and a div still had equal values
but no longer shared the allocation. After resetting the table in
`Document::set_zoom`, the original assertions passed through seven
scale and raster configurations. The targeted run passed all ten
shared-style tests.

```text
cargo test --locked --release -p div-dom --lib shared_styles::tests::
```

## Measurements before integration

The paired Windows ARM64 release probes used a private copy of
`97b1d081` with the earlier table and list changes, additional work
on scrolling and the framework, and the original font fallback.
Both copies contained the same application, dependencies and
rendering path. The only differences were the ten Rust files for
the style experiment. The measurements predate the final reset of
obsolete style slots on a change of surface and four more scale
cases in the regression test. The branch checks below include both.
The values show before and after. Each pair ran in newly started
processes and the launch order alternated.

### Building a scene

Timing covers application startup through the first prepared scene in
ten pairs of ordinary builds. It excludes rasterization and display.
Four separate pairs with a Rust counting allocator measured requests
since the ready checkpoint and live bytes at the first scene. These
numbers exclude native allocations. MB are decimal.

| Case | Time in ms | Allocation requests | Live Rust MB |
| --- | ---: | ---: | ---: |
| 5,000 text rows | 178.968 → 143.362 (-19.9%) | 791,984 → 621,915 (-21.5%) | 20.336 → 20.338 (+0.0%) |
| 5,000 styled rows | 185.957 → 142.353 (-23.4%) | 792,008 → 621,948 (-21.5%) | 20.348 → 20.350 (+0.0%) |
| 2,000 rich rows | 363.464 → 269.977 (-25.7%) | 1,790,025 → 1,442,138 (-19.4%) | 34.703 → 34.706 (+0.0%) |
| 100,000 virtual rows | 56.948 → 57.821 (+1.5%) | 18,875 → 16,301 (-13.6%) | 1.025 → 1.028 (+0.3%) |
| 4K virtual rows | 56.811 → 59.824 (+5.3%) | 29,525 → 25,062 (-15.1%) | 1.321 → 1.323 (+0.2%) |
| Move a box | 45.188 → 47.612 (+5.4%) | 1,558 → 1,486 (-4.6%) | 0.178 → 0.180 (+1.2%) |
| Animate 100 bars | 51.011 → 48.111 (-5.7%) | 7,122 → 4,962 (-30.3%) | 0.445 → 0.447 (+0.5%) |
| Edit a virtual row | 54.145 → 55.108 (+1.8%) | 18,792 → 16,218 (-13.7%) | 1.025 → 1.027 (+0.3%) |
| Edit a rich row | 128.740 → 109.766 (-14.7%) | 455,749 → 368,864 (-19.1%) | 9.273 → 9.276 (+0.0%) |
| Animate one bar | 53.755 → 49.630 (-7.7%) | 7,065 → 4,896 (-30.7%) | 0.446 → 0.448 (+0.5%) |

### Updating an existing scene

The timing probes ran 256 updates after 26 warmup updates, in eight
pairs. The allocation probes used 512 updates in four pairs. A cell
shows the median of the per-process measurements. A shorter run or a
different scroll position can change the number of style cache misses.

| Case | Median ms | p95 ms | Requests per update |
| --- | ---: | ---: | ---: |
| 100,000 virtual rows | 0.2790 → 0.2599 (-6.8%) | 0.7734 → 0.6621 (-14.4%) | 532.8 → 530.4 (-0.5%) |
| 4K virtual rows | 0.4772 → 0.4583 (-4.0%) | 1.1097 → 0.9992 (-10.0%) | 588.8 → 584.1 (-0.8%) |
| Move a box | 0.0381 → 0.0388 (+1.9%) | 0.0597 → 0.0970 (+62.4%) | 208.0 → 203.0 (-2.4%) |
| Animate 100 bars | 0.4841 → 0.2968 (-38.7%) | 1.0697 → 0.6689 (-37.5%) | 1,944.0 → 444.0 (-77.2%) |
| Edit a virtual row | 0.2976 → 0.2905 (-2.4%) | 0.6211 → 0.5299 (-14.7%) | 474.3 → 457.3 (-3.6%) |
| Edit a rich row | 0.9475 → 0.9494 (+0.2%) | 1.9201 → 1.8564 (-3.3%) | 951.0 → 934.0 (-1.8%) |
| Animate one bar | 0.1766 → 0.1753 (-0.8%) | 0.3558 → 0.3393 (-4.6%) | 112.5 → 97.5 (-13.3%) |

The moving box had a higher p95 in the first series, so I also ran
18 pairs with 96 warmup and 1,024 measured updates. The median
changed by less than 1% at both sizes. The p95 went down in the
smaller window and up at 4K. Here are the separate results.

| Case | Median ms | p95 ms |
| --- | ---: | ---: |
| Move a box | 0.0352 → 0.0355 (+0.9%) | 0.0633 → 0.0485 (-23.4%) |
| 4K moving box | 0.0353 → 0.0354 (+0.3%) | 0.0499 → 0.0591 (+18.3%) |
| Animate one bar | 0.1746 → 0.1718 (-1.6%) | 0.3651 → 0.3599 (-1.4%) |

### Why expire old entries

A separate experiment isolated the lifetime change on an earlier
version of these probes. I ran six pairs per size with 100,000 virtual
rows at 150% scale. After four warmup updates the scene advanced
2,750 times by 12 logical pixels. The probes took 344 samples per
process, one every eight steps, from step 4 through 2,748. Each
column gives the median across processes of the respective maximum.
The Rust counter includes transient allocations between observations.
A private working set sample can miss shorter spikes.

| Logical size | Peak live Rust MB | Largest private sample MB |
| --- | ---: | ---: |
| 1000 x 800 | 6.948 → 2.295 (-67.0%) | 14.381 → 7.905 (-45.0%) |
| 2560 x 1440 | 7.321 → 2.617 (-64.2%) | 13.750 → 8.458 (-38.5%) |

A cache clear can make a single sample at the end misleading. This
experiment measures the scene alone. A window and the graphics
driver can occupy considerably more memory.

## Verification on this branch

I tested the changes on `b3a7e8c0c1` using Windows ARM64, the
Vulkan Skia archive and a 4 MiB Rust test stack. The six engine
crates passed 9,095 tests in 228 binaries, with 7
ignored. The overlapping focused run passed 2,293 tests with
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

The native ABI check verified 165 symbols and ran 41 C and 35 C++ examples.

```text
cargo build --locked --release -p div-ffi --features div-compositor/vulkan
python tools/ffi/verify_abi.py --library out/cargo-lean/release/div_ffi.dll
```

In the dev profile, all 12 targeted sampling tests passed.

```text
cargo test --locked -p div-compositor -p div-engine --test targeted_sampling --features div-compositor/vulkan
```

## Sources

Original work and tests in Div. No new dependencies or upstream code.
