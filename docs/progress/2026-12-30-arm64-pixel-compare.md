# Engine comparison tests on ARM64, 30 December 2026

While bringing the full workspace into the ARM64 jobs, I hit a compiler
error in the test target of `pixel-compare`. Building the normal executable
had succeeded. The type mismatch is independent of the processor.

In `tests/fidelity/pixel-compare/src/main.rs`,
`adjacent_row_flex_items_keep_their_own_height_across_columns` declared
its helper's result as `Vec<div_layout::Fragment>`. Cloning the children
of a fragment now gives `div_layout::FragmentChildren` (see
`crates/div-layout/src/fragment.rs`). The helper now returns that shared
list directly. All the assertions are unchanged. The only code change
is inside `#[cfg(test)]` in this file.

## Verification

These checks used Rust 1.101.0 on Ubuntu 24.04 ARM64 in WSL. The local
checkout started at `621f6a1f` and also had the pending framework and
packaging work. No layout or paint code changed. With the Linux settings
in [the development guide](../DEVELOPMENT.md#build-and-test), the following
command first failed with E0308 at line 5265. After the change it passed
all five tests, including the assertions on both columns.

```sh
export FONTCONFIG_FILE="$PWD/crates/divui/tests/support/recorded_fonts.conf" FC_LANG=en
cargo test --locked --workspace --jobs 1 --bin pixel_compare \
  --features divui/desktop,divui/dialog,divui/menu,divui/notification,divui/tray,divui/http,divui/websocket,divui/testing,divui/live-css,div-ffi/linux
```

I compared the executables from `cargo build --locked --workspace --jobs 2
--features linux` in the same target directory before and after the change.
All 238,288,136 bytes in the ELF `.text` section matched. The only differing
bytes were in the build ID and the embedded source identity fields
`harness_sha256`, `source_tree_sha256` and `status_sha256`. Each executable
still reported its own identity with `pixel_compare build-source-identity`.

For both fixtures at each scale, the two executables wrote byte-identical
PNGs and identical damage reports. In each build all 144 mutations were
covered. Partial and presented frames matched full rasters, and replay
verification found no mismatched intervals in 156 frames.
These are focused checks. No renderer census was run.

Repeat with the two executables saved as `$before` and `$after`.

```sh
set -eu
mkdir -p out/columns
for suffix in 001 023; do
  id="wpt/css_break/flexbox_multi-line-row-flex-fragmentation-$suffix"
  for scale in 1 1.25 1.5 2; do
    for side in before after; do
      bin="$before"
      if [ "$side" = after ]; then bin="$after"; fi
      "$bin" render "$id" "out/columns/$side.png" --viewport 800x600 --scale "$scale"
      "$bin" damage-coverage --filter "$id$" --reuse verify --viewport 800x600 \
        --scale "$scale" > "out/columns/$side.log" 2>&1
    done
    cmp out/columns/before.png out/columns/after.png
    cmp out/columns/before.log out/columns/after.log
  done
done
```

## The three canvas blends

The ARM64 run of `crates/div-canvas/tests/chromium_traces.rs` used to check
only the dimensions of three canvases with separate Intel and AMD captures.
ARM64 has no x86 RCPPS fingerprint. Div now checks the exact byte differences
from the Intel captures on the matching OS. This does not assign an x86 CPU
class to ARM64. There is no selection based on which picture comes closest.
The Intel and AMD tests and the pinned images are unchanged.

I replayed the traces on Ubuntu ARM64 and compared the output with both
pairs of x64 recordings under `tests/fidelity/fixtures/canvas-traces-v1`.
The Linux and Windows references gave the same differences. Pixel indices
start at zero in row-major order.

| Canvas in `gradient-composite` | Index | Channel | Intel | Div on Linux ARM64 |
| --- | --- | --- | ---: | ---: |
| `color-dodge` | 180 | red | 56 | 57 |
| `hue` | 107, 299 | green | 86 | 87 |
| `saturation` | 79, 271 | red | 35 | 34 |
| `saturation` | 155 | red | 42 | 43 |

All other bytes on the three canvases matched Intel. Against AMD, hue and
saturation matched and color dodge differed at indices 83, 180 and 275.
With the new checks the test binary passed all three tests. It checked
70 traces, 289 canvases and 662 observations on Linux. A temporary test
confirmed it rejects a change in another channel, a moved change, a larger
change, a missing difference and a shorter byte slice. No Chrome on ARM
capture was used.

Repeat with the same Skia settings and `cargo test --locked -p div-canvas
--test chromium_traces -- --nocapture`.
