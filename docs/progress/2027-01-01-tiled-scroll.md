# Vertical scrolling across tile edges

1 January 2027

## Less work on a vertical scroll

Moving a strip of text can require copying the full width of the
viewport. That is expensive even when the only changing pixels
are in two narrow columns. The compositor now keeps two separate
sets of bounds. One describes all changes from the previous image.
The other describes the parts that need paint after a move.

- `div-paint/src/damage.rs` can recognize matching flat draws
  inside a hard clip. It checks the original geometry, text and
  paint, unit scale and vertical translation. It leaves unsupported
  transforms, effects and text positions on the general path.
- `div-compositor/src/lib.rs` can combine many short changes into
  bounded columns while keeping wide edges separate. It supplies
  the bounds from the unmoved comparison when no controls have
  to be restored or composed separately.
- `div-paint/src/partial_raster/frame.rs` moves the affected spans
  in row order, so overlapping destinations read the correct
  source. When the bounds are available and small enough, only
  their intersections with the exposed strip require paint.
  Independent damage survives. The existing update method still
  works without any extra bounds.
- `div-paint/src/partial_raster.rs` and `render.rs` preserve tile
  margins and dependencies when narrowing playback. The fallback
  for an unresolved extent is a full tile. `svg/boxes.rs` avoids
  walking clip references when there is no fragment to resolve.

The regressions include both scroll directions, tile edges, text,
overlapping destinations, excess rectangles and the separate
presentation of just the reported changes.

## Measurements before integration

I used a private Windows ARM64 build with the staged changes to
list storage, style reuse and the framework on `97b1d081`. The original
font fallback was in both builds. I checked the seven files that
differed between the two builds against the files for this change.
The results show before and after. Each pair ran in new processes,
in alternating order. The builds used release mode and 150% scale.

### Software drawing

Every case used 12 pairs. The scene advanced once per simulated
16 ms, scrolling 12 logical pixels per step. Each process warmed
up for 24 steps and measured 144 without waiting for the display.
Draw covers software composition. Total runs from the start of the
update through composition, including scene preparation. The table
summarizes the per-process measurements by their median. Pixel
counts cover rasterization. The probe counts a full viewport when
the renderer does not record a partial update.

| Scene | Draw ms | Total ms | p95 total ms | Raster pixels |
| --- | ---: | ---: | ---: | ---: |
| 5,000 text rows | 0.289 → 0.104 (-63.9%) | 0.611 → 0.430 (-29.5%) | 1.144 → 0.931 (-18.6%) | 191,115 → 10,815 (-94.3%) |
| 2,000 rich rows | 0.657 → 0.300 (-54.3%) | 1.148 → 0.728 (-36.6%) | 2.121 → 1.364 (-35.7%) | 645,554 → 147,678 (-77.1%) |
| 100,000 virtual rows | 0.614 → 0.287 (-53.3%) | 0.971 → 0.657 (-32.3%) | 1.978 → 1.258 (-36.4%) | 645,554 → 132,390 (-79.5%) |
| 1080p scroll | 0.640 → 0.276 (-56.8%) | 0.930 → 0.554 (-40.5%) | 1.746 → 1.165 (-33.3%) | 556,150 → 114,522 (-79.4%) |
| 4K scroll | 2.638 → 0.817 (-69.0%) | 3.375 → 1.344 (-60.2%) | 5.197 → 2.544 (-51.1%) | 1,147,300 → 195,970 (-82.9%) |
| 4K virtual rows | 2.485 → 0.790 (-68.2%) | 3.412 → 1.478 (-56.7%) | 5.128 → 2.854 (-44.4%) | 1,147,300 → 194,862 (-83.0%) |

### Running a window

Six pairs per case used the software backend, and another six used
automatic selection. Each process warmed up for 26 updates and ran
96 measured updates on an isolated Windows desktop. CPU covers the
process per update. The interval is the elapsed time between callback
samples. Private MB is the resident private working set during
activity. The last column counts the processes that had selected
Vulkan by that sample. Preparing a device can affect a reading even
while software still presents.

| Case | Software CPU ms | Software p95 interval ms | Auto CPU ms | Auto private MB | Auto Vulkan of 6 |
| --- | ---: | ---: | ---: | ---: | ---: |
| 5,000 text rows | 3.82 → 3.58 (-6.4%) | 18.37 → 18.29 (-0.4%) | 4.23 → 3.66 (-13.5%) | 33.5 → 33.5 (+0.0%) | 0 → 0 |
| 2,000 rich rows | 4.80 → 4.56 (-5.1%) | 18.81 → 18.94 (+0.7%) | 7.57 → 4.96 (-34.4%) | 154.6 → 49.9 (-67.7%) | 5 → 0 |
| 100,000 virtual rows | 4.48 → 4.23 (-5.5%) | 18.99 → 18.64 (-1.8%) | 7.41 → 3.91 (-47.3%) | 116.0 → 13.8 (-88.1%) | 6 → 0 |
| 1080p scroll | 4.64 → 3.74 (-19.3%) | 18.82 → 18.52 (-1.6%) | 7.00 → 4.88 (-30.2%) | 120.8 → 72.2 (-40.2%) | 6 → 0 |
| 4K scroll | 8.79 → 5.86 (-33.3%) | 20.23 → 19.88 (-1.7%) | 7.57 → 7.73 (+2.2%) | 121.3 → 121.5 (+0.2%) | 6 → 6 |
| 4K virtual rows | 8.30 → 5.86 (-29.4%) | 20.23 → 19.84 (-1.9%) | 8.06 → 8.71 (+8.1%) | 116.8 → 116.6 (-0.1%) | 6 → 6 |
| 4K moving box | 1.79 → 1.06 (-40.9%) | 17.43 → 17.44 (+0.1%) | 1.38 → 1.30 (-5.9%) | 37.6 → 37.6 (+0.0%) | 0 → 0 |

The scene experiment isolates the draw cost. A small change in raster
time can also change when Auto prepares Vulkan. Neither experiment
measures physical scanout.

### Additional local checks

For both variants, on 86 traces I checked 6,678 frames against a full
software draw and then updated a separate bitmap using only the
reported damage. Both comparisons matched on every frame. The frame
sequence digests also matched across versions. The renderer reported
4,554 shifted frames before and 5,989 after.

An additional text probe on the selected prototype compared 3,584
frames across seven scales. It used partial updates for all 3,584,
including 925 with a shift. No incorrect or stale pixels were found.

## Verification on this branch

I tested the changes on `6f6e926e8f` using Windows ARM64, the
Vulkan Skia archive and a 4 MiB Rust test stack. The six engine
crates passed 9,101 tests in 228 binaries, with 7
ignored. The overlapping focused run passed 2,299 tests with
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

Original work and tests in Div. No new dependencies or upstream code.
