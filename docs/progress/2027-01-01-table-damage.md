# Table backgrounds and curved edges during scrolling

1 January 2027. Engine track. Local Windows ARM64 results on
`97b1d0813e` with the changes in this revision.

## Why a small animation could redraw the whole window

`crates/div-paint/src/painter.rs` paints a row background through
`table_part_clip::for_each_part`. Its parameter used to borrow Skia's
raw canvas even for a whole cell. The conversion in
`paint_record.rs` marks the recording incomplete because raw
operations can escape observation. The conservative fallback then
reports full damage on an unrelated change.

`table_part_clip.rs` now takes the tracking canvas. Split cells
still save, clip and restore for each part. An ordinary cell needs
no extra operation. The fallback remains in force for raw access.

In `crates/div-engine/tests/paint_damage.rs`, recoloring the box
beside a table originally damaged all 320 × 240 pixels at unit scale.
The new test requires the 800 changed pixels to lie inside the
reported damage and the damage to fit inside 42 × 22. It also changes
a row color and compares a retained frame with a fresh one. It runs
at 100%, 125%, 150%, 175% and 200%, with separate and collapsed
borders. The area bound measures damage. Drawing time depends on the renderer.

## When copying old pixels changes an edge

Allowing partial updates exposed differences also reproducible without
a table. In `crates/div-paint/src/damage.rs`, a solid fill can acquire
an antialiased edge from a rounded or polygon clip. The recorder now
retains those edges too. In `render.rs` the scroll clip can cut
coverage in the middle of a tile, including a short last tile. Check
the old and new bounds in the direction of motion. A curved edge
can also change coverage within one tile after an integral shift.
Redraw its bounds while retaining the shift for the rest of the
picture. This can cost more when scrolling many rounded items.

The new cases in `crates/div-engine/tests/partial_raster_curves.rs`
check both axes, both directions and the same five scales. They
require a real shift and compare the resulting bytes with a fresh
compositor on every step. Before the clip repair the first differing
pixels included (15, 0) after a 68-pixel scroll at unit scale and
(15, 284) after 12 CSS pixels at 125%. With only the clip repair, an
arc still differed at (311, 35) after a horizontal scroll of 48 CSS
pixels at 175%.

A lone 38 × 32 box with a four-pixel corner radius isolates another
case. At 125% the second four-CSS-pixel scroll step moved it by five
device pixels. The first difference was at (194, 52). Another box
in the tile could force a repaint and hide this difference. The
test covers both a colored rounded box and a square fill clipped by
a rounded parent. Each case now passes.

## Verification

The local release tests used the Vulkan Skia archive and a 4 MiB Rust
test stack. The focused run passed 2,274 tests with four ignored.
The four print tests passed. With `DIV_REST_COMPARE` set to the pages
recorded on `23051844`, all 93 component pages matched. Clippy had
no findings on the changed lines.

```text
cargo test --locked --release --no-fail-fast -p div-dom -p div-compositor -p div-engine -p div-paint -p div-style -p div-layout --features div-compositor/vulkan --lib --test partial_raster --test partial_raster_curves --test backdrop_tiles --test paint_damage --test layered_paint_diagnostics --test source_layer_raster
cargo test --locked --release -p divui --features startup-timing --test print_oracle --test rest_pages -- --nocapture
cargo clippy --locked --release -p div-style -p div-dom -p div-layout -p div-paint -p div-engine -p div-compositor --features div-compositor/vulkan --lib --tests
```

A separate local stress probe placed six rows of six SVG icons,
rounded clips, round rectangles or clipped polygons at fractional
coordinates and scrolled by four CSS pixels per frame for 72 frames,
reversing direction midway. It compared fresh and retained pixels
at the five scales. All 1,440 vertical and 5,760 horizontal frames
matched. The single-item version originally differed on 136 of
576 horizontal frames at 125% for the two rounded cases. The same
frames now match, along with the rest of that 5,760-frame sweep.
Varying positions, radii and shape types, including borders, shadows
and discs, gave 46,080 more exact frames. All 900 frames in a
separate local application check also matched, including
reconstruction using the reported damage. The committed regression
tests above run without these local probes.

### Other local comparisons

The broader engine run passed 9,075 tests with 7 ignored in
228 test binaries. This overlaps the focused run. The gallery
checked 60 frames in each of 11 interactions. In the offscreen
comparison all 30,720 frames matched, including 13,769 after scrolling.

The [software comparison procedure](2026-12-31-software-frame.md)
ran under the census lock. The 5,932 expanded-v36 fixtures and
1,124 Grid and dialog coverage cases at four profiles matched Div
`23051844` on this host. All 28,224 RGBA and PNG digest pairs matched
without additions or omissions. The sorted manifest SHA-256 was
`55e6f51ae741c248cb7388e2156ad3cc22652ee1d44b08e44c12e22a284e6a6f`.

The NVIDIA RTX Spark N1X passed the ten compositor tests and three
hidden Win32 window tests. Retained and fresh Vulkan readbacks
matched across 680 frames per build, and all sequence hashes matched
the build from the previous [scrolling checks](2026-12-31-scroll-damage.md).
The same software versus Vulkan differences remain in the compositor.
At 100% and 150% the rounded example differs in 70 and 121 pixels,
and text in 1,965 and 1,484. Six other pairs match exactly.

```text
cargo test --locked --release --no-fail-fast -p div-engine -p div-layout -p div-style -p div-paint -p div-dom -p div-compositor --features div-compositor/vulkan --tests
cargo build --locked --release -p div-compositor -p components-gallery --features div-compositor/vulkan
out/cargo-lean/release/components-gallery.exe --frame-times --check
cargo test --locked --release -p div-compositor --features vulkan-win32-test --lib -- gpu::tests:: private_desktop:: --nocapture --test-threads=1
python tools/release/build_v02_linux.py --verify-source
python tools/accountability/audit.py --repository-only
python tools/licensing/generate_notices.py --check
```

The release source, repository audit and notices checks passed.
These local comparisons do not establish renderer or release
qualification.

### Rerun after the CI repair

I reran the three damage and raster test binaries on `32d17c7580`
with the same five source and test files. They passed 26 tests
with 0 ignored.

```text
cargo test --locked --release -p div-engine -p div-compositor --features div-compositor/vulkan --test paint_damage --test partial_raster_curves --test partial_raster
```

## Sources

Original changes and tests in Div. No new dependencies or upstream code.
