# Rounded edges inside a partially repainted layer

2 January 2027

## What went wrong

Repainting a rounded corner in an opacity layer can change the
coverage of two pixels even if the redraw contains the whole curve.
The software renderer now preserves the tile's top and left and
copies just the damage. In a local sequence of 4,096 edits and
scrolls, 87 retained frames differed from full redraws before this
repair. All 4,096 matched after it.

A retained software frame replays the original picture on the same
tile. The outer canvas transform stays the same. The clip can still
move the origin of a layer inside the picture. A rounded rectangle
painted through that layer can round its antialiasing differently.
A child painted after the background is important in the regression
test. Without it the opacity can fold into the background instead.

On `843949a1d5`, the new test failed at physical pixel (22, 40) when
the box moved from x = 20 to 21 with y = 6.5 and scale 1. It now
passes at 100%, 125%, 150%, 175% and 200%. The test also moves
the box partly offscreen and across tile boundaries and checks that
the small move still has a small transfer.

```text
cargo test --locked --release -p div-engine -p div-compositor --features div-compositor/vulkan --test partial_raster_curves -- moving_a_rounded_layer_uses_the_full_tile_origin --exact
cargo test --locked --release -p div-paint -p div-compositor --features div-compositor/vulkan --lib a_layered_curve_keeps_the_tile_origin_even_when_the_damage_contains_it
```

## What changed

In [partial_raster.rs](../../crates/div-paint/src/partial_raster.rs),
`enclose` keeps the existing bounds search. If that search touches
a curved edge in a layer, it preserves the original tile origin,
including the leading bleed. The far edges still stop at the
enclosed draws. The two flags come from the existing recording.
A clip wholly inside the guaranteed solid interior remains eligible
for the smaller replay.

In [render.rs](../../crates/div-paint/src/render.rs), the anchored
choice separates the raster clip from the part copied back to the
retained surface. Making the origin stable does not extend the
transfer to the top left of the tile. The fallback for a chain of
edges that has not converged after three passes is unchanged. The
full raster and Vulkan paths are unchanged.

## Independent Windows ARM64 checks

The numbers here come from local release probes on `843949a1d5`
and the same revision with the changed software replay. They
measure this change separately from the branch checks below.

| Sequence | Frames | Different before | Different after |
| --- | ---: | ---: | ---: |
| Varying the radius, position, opacity, child and nearby rule | 960 | 28 | 0 |
| Eight shapes, 405 × 325 logical pixels | 20,480 | 944 | 0 |
| Same shapes, 640 × 480 physical pixels | 20,480 | 2,004 | 0 |
| Editing and scrolling 500 component rows | 4,096 | 87 | 0 |

Each probe compares all retained RGBA bytes with a fresh raster
of the same scene. The two shape sequences cover five scales. They
took the partial path 12,264 and 20,440 times, respectively. Each
set deliberately targets fractional positions. The counts do not
predict incidence in applications.

In the component sequence, each affected frame had exactly two
different pixels. The largest channel difference was four out
of 255. `23051844` and `0b45addb` already had 50 such frames.
The other 37 appeared between `0b45addb` and `bff11be4`.
`bff11be4` and `843949a1` agreed throughout. The fresh raster
fingerprints agreed at every step across all those builds and the
repair. Three more sequences of 4,096 changes each matched their
full redraws before and after the repair.

## Cost

Each entry gives the median before → after in a separate set of
paired software runs. The first two cases used 2,048 updates each
and the third 1,024. Each update changed a style, opacity,
translation or scroll. A client held one frame out of every 64
across seven more updates. These runs omitted the additional full
raster and checked sampled images and geometry against the traces.

| Software updates | Pairs | CPU ms | p50 ms | p95 ms | Private MB | Live Rust MB |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| 500 components | 8 | 3.048 → 2.640 | 2.408 → 2.168 | 6.240 → 5.857 | 24.179 → 24.365 | 15.031 → 15.031 |
| 1,200 simple rows | 8 | 1.724 → 1.705 | 1.324 → 1.328 | 3.463 → 3.395 | 17.779 → 17.701 | 9.436 → 9.436 |
| 500 transformed rows | 6 | 1.465 → 1.472 | 1.333 → 1.340 | 2.731 → 2.782 | 10.775 → 10.902 | 6.227 → 6.224 |

CPU changes in row order were -13.4% (5/8 lower), -1.1% (3/8 lower), +0.5% (2/6 lower). Counts give the number of
pairs with lower CPU after the change. The time columns use
milliseconds per update, the memory columns decimal MB at the end of
the updates. The laptop was shared. I alternated which version ran
first and repeated pairs if I detected another Cargo build. These
numbers include scheduling noise and do not measure presentation
latency. The goal is exact rendering while retaining bounded work.

### Repeating the comparison on each processor

The first bitmap time also varied widely across launches. I repeated
the control and both alternatives on each of the 20 logical processors
in turn, with rotating order and 512 updates per process. Times below
are medians across processors. Each percentage is the median of the
20 per-processor changes. These shorter tests hold processor selection
constant within each group. The median percentage can differ from
the percentage between the two median times, even in sign. In the
transformed case CPU fell in 11 of the 20 pairs despite the higher
median across all processors.

| Updates | CPU ms | Paired CPU | p50 ms | Paired p50 | p95 ms | Paired p95 |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| 500 components | 4.593 → 4.745 | +4.8% | 4.023 → 4.210 | +9.9% | 8.350 → 10.233 | +4.4% |
| 1,200 simple | 1.801 → 1.816 | +4.3% | 1.500 → 1.495 | +3.7% | 4.181 → 4.050 | +0.6% |
| 500 transformed | 1.633 → 1.907 | -1.4% | 1.556 → 1.861 | +0.6% | 3.026 → 2.840 | -1.2% |

For comparison, redrawing the full tile gave the following results.

| Updates | CPU ms | Paired CPU | p50 ms | Paired p50 | p95 ms | Paired p95 |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| 500 components | 4.593 → 4.974 | +13.4% | 4.023 → 4.565 | +9.1% | 8.350 → 10.195 | +14.3% |
| 1,200 simple | 1.801 → 2.151 | +16.7% | 1.500 → 1.850 | +22.6% | 4.181 → 4.485 | +11.5% |
| 500 transformed | 1.633 → 1.938 | +11.5% | 1.556 → 1.901 | +10.0% | 3.026 → 2.870 | +4.6% |

## Verification on this branch

I tested the changes on `902b845749` using Windows ARM64, the
Vulkan Skia archive and a 4 MiB Rust test stack. The six engine
crates passed 9,106 tests in 228 binaries, with 7
ignored. The overlapping focused run passed 2,304 tests with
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

## Sources

Original Div code and tests. No new dependencies or upstream code.
