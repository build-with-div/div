# One retained buffer per software frame, 31 December 2026

## What stays in memory

`SoftwareCompositor` in `crates/div-compositor/src/lib.rs` used to keep a
Skia surface for the tiles plus a separate RGBA copy of the same frame.
With viewport controls it also kept a third, composed surface. The retained
scroll path took a snapshot before moving the content. A 3840 × 2160 buffer
costs 33,177,600 bytes.

`crates/div-paint/src/partial_raster/frame.rs` now lends the RGBA buffer
to Skia for each draw. A caller can retain the returned frame across any
number of updates. `PixelBuffer` detaches on the first write if a reader
still holds it. An unchanged frame stays shared. Whole-pixel scrolls move
the overlapping rows in the right direction, then repaint the exposed
strips and other damage. The copy reads only from inside the scroll clip.

The recorder in `damage.rs` keeps the bounds of individual viewport
control draws. One rectangle around both scrollbars could span the full
viewport. Before painting the controls the raster saves just the disjoint
spans under them. On the next update it restores those pixels before any
move or redraw. An incomplete observation conservatively covers the
viewport. Fractional height closure reads only the first scanline.

`render.rs` still draws the picture into native premultiplied sRGB tiles,
including bleed pixels and the same clips for sensitive draws. A fully
opaque region can replace its destination directly. Translucent regions
still blend over white. Untiled pictures and viewport controls draw in
native order. Presentation bytes are always RGBA. The public native-surface
path and the software frame use the same tile selection and damage rules.
The optional Ganesh GL cache keeps its completed readback. Changes of
presentation scale or configuration invalidate reported damage even when
the picture is shared. The recording and its presentation must describe
the same physical pixel dimensions.

## Local measurements

Compared `23051844` and `bdf9c678` on one Windows ARM64 host with
Rust 1.101.0, release builds and the same prebuilt Skia. MB are decimal.
Private working set includes native allocation and allocator slack. It
excludes shared pages. It is distinct from total working set and commit.

| Workload | Private MB before | After | Reduction |
| --- | ---: | ---: | ---: |
| Headless document, 1000 × 800 | 8.77 | 5.55 | 36.7% |
| Same, mixed scripts and emoji | 11.34 | 8.13 | 28.3% |
| Hidden software window, 1500 × 1200 | 24.54 | 17.31 | 29.4% |
| Scrollable, 1920 × 1080 | 28.88 | 12.34 | 57.3% |
| Same, after scrolling | 37.92 | 12.93 | 65.9% |
| Scrollable, 3840 × 2160 | 103.50 | 37.13 | 64.1% |
| Same, after scrolling | 104.02 | 38.37 | 63.1% |

The hidden window ran at 150% display scale with a two-second idle
interval. Private commit there fell from 25.98 to 18.75 MB and total
working set from 48.36 to 41.00 MB. With automatic backend selection,
the window used software and private working set fell from 24.52 to
17.30 MB. Process launch time varied. These numbers describe memory at
rest, with one frame in use. A caller retaining multiple different frames
will still pay for those frames. A large document dominated by layout
allocations saves a much smaller fraction of its memory.

| Operation | Draw ms before | After | Reduction | End-to-end ms before | After |
| --- | ---: | ---: | ---: | ---: | ---: |
| 1080p row update | 0.387 | 0.104 | 73.2% | 0.561 | 0.237 |
| 1080p background | 3.722 | 0.954 | 74.4% | 5.135 | 1.996 |
| 1080p scroll | 1.538 | 0.342 | 77.8% | 1.796 | 0.470 |
| 4K row update | 1.709 | 0.209 | 87.8% | 2.058 | 0.435 |
| 4K background | 18.258 | 5.684 | 68.9% | 19.747 | 7.265 |
| 4K scroll | 8.638 | 1.431 | 83.4% | 9.025 | 1.740 |

The table entries are medians of eight alternating process pairs, four
for each hidden window configuration. At 320 × 240 with 20 rows and no
scrollbars, private working set fell from 2.12 to 1.80 MB. A row update
took 0.079 ms before and 0.078 ms after, including the scene update.

The scrolling probe used 200 block rows 32 px high, alternating solid
and translucent colors. It dropped the returned frame after each render,
changed the second row, changed the background of the root, then toggled
its scroll offset between 0 and 26 px. Each timing is the median of 37
frames per process after four warmups. Timed drawing starts after
`Engine::scene` and ends when `SoftwareCompositor::render` returns.
End-to-end frame time here includes the application change and scene
work and excludes OS presentation. The probe and byte-comparison
wrapper were local diagnostics.

## Application timings

In four alternating pairs of application runs, the chart tooltip's
median draw went from 0.635 to 0.440 ms, and its whole frame went
from 2.715 to 2.360 ms. The component gallery still repainted all
24 tiles for a hover. Its median hover draw went from 21.04 to 19.67 ms,
and the whole frame went from 33.27 to 31.91 ms. The native select arrow
in `crates/div-paint/src/select_control.rs` still causes a conservative
full repaint. A local trace found that its draw asks for the untracked
Skia canvas. That is separate from the memory occupied by the frame.

The existing `v02_perf` interaction loop alternates the opacity of one
of 100 elements in a 128 × 128 window. Throughput was 4,419 then
4,426 interactions/s in four alternating pairs. The 95th percentile of
the first 200 timed interactions varied from 0.253 to 0.444 ms before
and 0.243 to 0.664 ms after, with medians of 0.343 and 0.423 ms.
A separate local probe kept the warmup and timed the full 10,000
interactions for that percentile in 6 more alternating pairs.
The medians were 0.389 and 0.379 ms.
Every run reported no change in owned object counts, and zero layout,
paint and raster work for unchanged input. This was a local Windows
run of the smoke benchmark.

## Verification

- The gallery verified all 60 frames for each of eleven interactions
  against fresh rasters, including motion, scrolling and window resizing.
- On the working branch, 876 focused release tests passed. The one
  Linux FreeType oracle is ignored on Windows. The same counts passed in
  debug. The new tests compare the software path with native-surface
  replay, retain previous frames across writes, cover overlapping and
  clipped scrolls and check presentation changes. All 93 application
  pages and the headless sample matched their saved baseline bytes.
- A local driver in `tests/fidelity/pixel-compare` used the existing
  fixture registry, viewport profiles and per-case raster configurations.
  Each scene was rendered by a fresh software compositor to raw RGBA and
  separately to PNG. Across the 5,932 expanded-v36 cases, 1,053 grid
  cases and 71 dialog cases, all four profiles matched `23051844` for
  both byte sequences. There were zero differences in 28,224 pairs.
  The SHA-256 of each sorted JSONL list of profile, ID, RGBA hash and
  PNG hash was
  `55e6f51ae741c248cb7388e2156ad3cc22652ee1d44b08e44c12e22a284e6a6f`.
  The driver split the fixture modules into four groups for compilation.
  Only the driver used opt-level 0 and 128 codegen units. Both runs used
  `python tools/qualification/census_lock.py run --wait --write-dir out`.
- The four list probes checked the initial image, the scrolled image and
  the client rectangles for all div elements before and after scrolling. Two
  used 5,000 rows of inline styles. Two used 2,000 component rows, with
  and without the preset. All sixteen files were identical.
- The native ABI check ran all 41 C and 35 C++ examples and verified
  165 symbols. The source check, repository audit, generated notices,
  rustfmt on the changed files and `git diff --check` passed. Clippy
  reported no warnings on changed lines. The optional GL build was
  unavailable with the local ARM64 Skia archive.

The application measurements use the existing `rest_memory` and
`rest_pages` targets in `crates/divui/tests`, plus `--frame-times` in
`examples/rust/components-gallery` and `examples/rust/chart-dashboard`.
`--check` compares each retained gallery frame with a fresh drawing.

```text
cargo test --locked --release --no-fail-fast -p div-paint -p div-compositor -p div-engine --features div-compositor/vulkan --lib --test partial_raster --test partial_raster_curves --test backdrop_tiles --test paint_damage --test layered_paint_diagnostics --test source_layer_raster
cargo test --locked --release -p divui --features startup-timing --test rest_memory -- --hidden-window --software
cargo test --locked --release -p divui --features startup-timing --test rest_memory -- --measure --seven
cargo test --locked --release -p divui --features startup-timing --test rest_pages
cargo run --locked --release -p components-gallery -- --frame-times --check
cargo run --locked --release -p chart-dashboard -- --frame-times
cargo run --locked --release -p div-engine --example v02_perf --features div-compositor/vulkan
cargo build --locked --release -p div-ffi --features div-compositor/vulkan
python tools/ffi/verify_abi.py --library out/cargo-lean/release/div_ffi.dll
python tools/release/build_v02_linux.py --verify-source
python tools/accountability/audit.py --repository-only
python tools/licensing/generate_notices.py --check
```

The first CI run of `python tools/qualification/generate_renderer_contract.py --check`
found the new raster file missing from the style inventory. Regenerating
`style_inventory()` with that tool added the file to 17 consumer lists.
All 342 field classifications are unchanged. The full contract check
uses the pinned Acorn parser and WPT checkout on CI.

The commands used `CARGO_TARGET_DIR=out/cargo-lean` and a 4 MiB Rust
thread stack on this host. For `rest_pages`, use `DIV_REST_BASE` on the old binary and
`DIV_REST_COMPARE` on the new binary pointed at the same output directory.
The headless app used `DIV_REST_RGBA` to compare its first frame.
The separate image-presence mode of `tools/accountability/audit.py`
requires historical `chromium.png` and `openui.png` pairs for 5,731 tests
which are absent locally. Its repository checks passed. The software
comparison does not establish GPU, Chrome or release qualification.

## Sources

Original work using the existing Rust and Skia APIs. No new dependencies.
