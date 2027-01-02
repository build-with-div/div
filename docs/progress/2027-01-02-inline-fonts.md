# Sharing fonts during inline layout

2 January 2027

## Scope

Shaping a text item, sizing its line and measuring inline boxes can
ask for the same font. Share that result for a single layout pass.
Keep at most 16 recently resolved entries and check both the identity
of the immutable style fields and the font collection's identity and
generation. Font selection, shaping and fallback algorithms are unchanged.

The owner is inline layout. In
`crates/div-layout/src/inline/collected_items.rs` the existing pass
memo previously held primary font metrics by style address. A bounded
list of resolved fonts now supplies both those metrics and the font
used to shape the text. Holding a style clone prevents address reuse
and ensures a change gets its own copy. A resolved font keeps its
collection alive. The outermost layout drops the list. A miss uses the
existing resolver, and an evicted entry can be resolved again.

In the same directory, `items_builder.rs` uses the memo when shaping
text and `algorithm.rs` uses it for the line strut in both layout
paths. `collected_items_tests.rs` checks sharing, changed values,
separate collections, registration and removal, eviction and release
at pass end. The existing mixed-document test compares layout with
and without the caches.

## Private measurements before integration

In paired local tests of the implementation before integration,
2,000 rich rows needed 21.4% fewer allocations and reallocations to
reach first content. The median first scene took 226.5 ms before and
203.6 ms after. Peak Rust memory fell from 42.09 to 40.90 MB.
Live Rust memory at first content stayed at 35.21 MB.

These are paired Windows ARM64 release runs from `4f23e27396`
with only these three implementation files changed. The paired client
and traces were local diagnostic inputs. These numbers do not measure
the merged framework or establish renderer qualification. They exclude
the later changes on other tracks.

In a separate diagnostic run of the same reference, I sampled 89,453 of
1,430,261 Rust allocation and reallocation requests through initial
layout for 2,000 rich rows. Two font selection and two family cloning
sites accounted for 21.46% of samples. This diagnostic ended earlier
than the first-content measurement.

Each comparison shows the earlier median and the trial median. Each
pair ran two fresh processes, alternating order. The scene tests used
a 1,000 by 800 logical viewport except for the specified 1080p and 4K
cases. Scaling was 150%. The 5,000-row tests scrolled ordinary text.
The rich list gave each row an avatar, two labels and an amount.
A virtual list mounted the current range. The two document scrolling
cases used 300 rows.

### First content

Time comes from ten pairs without counters. Requests and peak Rust
memory come from two pairs with counters. Requests start after setup.
Peak Rust memory includes the setup costs and excludes native allocations.
The two static cases have no repeated updates.

| Workload | First scene ms | Requests | Peak MB |
| --- | ---: | ---: | ---: |
| Empty | 1.34 → 1.16 (-13.4%) | 1,351 → 1,351 (+0.0%) | 0.20 → 0.20 (+0.0%) |
| Hello | 2.29 → 2.70 (+18.0%) | 1,536 → 1,531 (-0.3%) | 0.23 → 0.23 (+0.0%) |
| 5,000 text rows | 93.63 → 81.97 (-12.5%) | 621,901 → 516,907 (-16.9%) | 26.35 → 25.76 (-2.3%) |
| 5,000 styled rows | 97.49 → 87.14 (-10.6%) | 621,934 → 516,940 (-16.9%) | 26.37 → 25.77 (-2.3%) |
| 2,000 rich rows | 226.46 → 203.59 (-10.1%) | 1,438,304 → 1,130,346 (-21.4%) | 42.09 → 40.90 (-2.8%) |
| 2,000 virtual rows | 7.81 → 7.89 (+1.0%) | 16,625 → 14,448 (-13.1%) | 1.13 → 1.12 (-0.5%) |
| 100,000 virtual rows | 8.14 → 7.83 (-3.8%) | 16,607 → 14,417 (-13.2%) | 1.13 → 1.12 (-0.5%) |
| Edit a rich row | 61.74 → 56.91 (-7.8%) | 370,573 → 291,131 (-21.4%) | 11.13 → 10.83 (-2.7%) |
| Edit a virtual row | 7.72 → 8.68 (+12.5%) | 16,524 → 14,296 (-13.5%) | 1.13 → 1.12 (-0.5%) |
| One animated bar | 2.90 → 3.05 (+5.2%) | 5,002 → 5,004 (+0.0%) | 0.60 → 0.60 (+0.0%) |
| 100 animated bars | 3.21 → 3.00 (-6.6%) | 5,068 → 5,070 (+0.0%) | 0.55 → 0.55 (+0.0%) |
| Moving box | 1.71 → 1.49 (-13.0%) | 1,493 → 1,493 (+0.0%) | 0.23 → 0.23 (+0.0%) |
| 1080p scroll | 40.92 → 35.98 (-12.1%) | 224,189 → 178,278 (-20.5%) | 7.06 → 6.92 (-2.1%) |
| 4K scroll | 41.38 → 37.46 (-9.5%) | 224,405 → 179,452 (-20.0%) | 7.06 → 6.92 (-2.1%) |
| 4K moving box | 1.76 → 1.55 (-12.1%) | 1,493 → 1,493 (+0.0%) | 0.23 → 0.23 (+0.0%) |
| 4K virtual rows | 11.09 → 8.59 (-22.5%) | 25,627 → 21,587 (-15.8%) | 1.44 → 1.43 (-0.3%) |

### Longer runs

Repeated update times varied, including on scenes with no text. In
ten pairs of short runs the trial had a lower p95 in 5 of 14
active cases. I repeated these 12 cases with 96 warmup steps and 1,024
timed updates per process in 12 pairs. The intervals are unpaced scene
callbacks. This change targets startup, with no general claim about
steady update speed.

| Workload | Median ms | p95 ms |
| --- | ---: | ---: |
| 5,000 text rows | 0.292 → 0.296 (+1.6%) | 0.640 → 0.636 (-0.7%) |
| 5,000 styled rows | 0.311 → 0.309 (-0.6%) | 0.689 → 0.695 (+0.9%) |
| 2,000 rich rows | 0.415 → 0.413 (-0.4%) | 0.879 → 0.860 (-2.1%) |
| 100,000 virtual rows | 0.264 → 0.261 (-1.0%) | 0.688 → 0.682 (-1.0%) |
| Edit a virtual row | 0.286 → 0.282 (-1.3%) | 0.538 → 0.625 (+16.0%) |
| One animated bar | 0.178 → 0.178 (+0.0%) | 0.281 → 0.337 (+20.0%) |
| 100 animated bars | 0.298 → 0.300 (+0.7%) | 0.548 → 0.573 (+4.7%) |
| Moving box | 0.035 → 0.036 (+2.4%) | 0.056 → 0.057 (+1.0%) |
| 1080p scroll | 0.254 → 0.252 (-0.8%) | 0.503 → 0.482 (-4.3%) |
| 4K scroll | 0.438 → 0.434 (-0.9%) | 0.886 → 0.854 (-3.6%) |
| 4K moving box | 0.035 → 0.036 (+0.7%) | 0.055 → 0.056 (+1.6%) |
| 4K virtual rows | 0.465 → 0.470 (+1.2%) | 1.008 → 0.994 (-1.4%) |

I also repeated startup in smaller scenes with 24 pairs. The native
runs used automatic rendering, 26 warmup steps and 72 measured updates
in six pairs. First callback time was lower in 10 of 16
native cases, CPU time per update in 8 of 14 active cases
and the p95 callback interval in 5 of 14. These
include scheduling and driver costs.

| Workload | First scene ms |
| --- | ---: |
| Empty | 1.573 → 1.351 (-14.2%) |
| Hello | 3.018 → 2.778 (-8.0%) |
| 2,000 virtual rows | 8.716 → 7.728 (-11.3%) |
| Edit a virtual row | 7.964 → 8.698 (+9.2%) |
| One animated bar | 3.761 → 3.364 (-10.6%) |
| 100 animated bars | 3.668 → 3.376 (-8.0%) |
| Moving box | 1.531 → 1.821 (+18.9%) |

The short automatic comparison used more CPU on the 100,000-row
list in all six pairs. I repeated it, a 4K virtual list and an
animation control using each renderer explicitly, with 90 warmup
updates and 180 timed updates. Each entry below summarizes six pairs.

| Workload | Software CPU ms | Vulkan CPU ms | Software p95 ms | Vulkan p95 ms |
| --- | ---: | ---: | ---: | ---: |
| 100,000 virtual rows | 4.427 → 4.384 (-1.0%) | 4.253 → 3.906 (-8.2%) | 19.08 → 18.98 (-0.5%) | 18.53 → 18.54 (+0.0%) |
| One animated bar | 1.389 → 1.736 (+25.0%) | 3.385 → 3.125 (-7.7%) | 17.54 → 17.51 (-0.1%) | 17.95 → 17.63 (-1.7%) |
| 4K virtual rows | 8.767 → 8.247 (-5.9%) | 4.688 → 4.557 (-2.8%) | 20.16 → 19.80 (-1.8%) | 18.75 → 18.75 (+0.0%) |

The animation control used more CPU in five of those six software
pairs. I repeated that case with 60 warmup and 480 timed steps across
12 additional pairs. CPU per update was 1.774 → 1.644 (-7.3%)
ms and the p95 callback interval was 17.51 → 17.53 (+0.1%)
ms. These process totals can vary even on a scene without visible text.
The measured number of Rust allocations per update was unchanged.

## Generated style inventory

The first CI run reported a stale `author-style-inventory.json`.
I regenerated it with `style_inventory()` from
`tools/qualification/generate_renderer_contract.py` and checked the
result against a second generation. The scanner no longer sees the
old metrics cache's `.clear()` call. It now sees the test's assignments
to `font_size`. Only those two consumer paths changed. The field counts,
classifications and rendering code stayed the same in this update.

## Verification on this branch

I tested the changes on `0e2f7de326` using Windows ARM64, the
Vulkan Skia archive and a 4 MiB Rust test stack. The six engine
crates passed 9,104 tests in 228 binaries, with 7
ignored. The overlapping focused run passed 2,302 tests with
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

I also ran the 6 collected item tests in the
development profile. The separate text suite passed 1203
tests with 1 ignored.

```text
cargo test --locked -p div-layout --lib -- inline::collected_items_tests:: --test-threads=1
cargo test --locked --release -p div-text --lib --tests --no-fail-fast
```

## Sources

Original work and tests in Div. No new dependencies or upstream code.
