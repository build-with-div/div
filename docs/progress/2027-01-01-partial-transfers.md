# Automatic Vulkan preparation during partial Win32 updates

1 January 2027. Framework track.

## Decision

When less than half a Win32 window changes, the software presenter
can update just those areas. In Auto, charge one third of
the measured raster duration for such updates in the rolling budget.
After a light partial update, give a change in workload up to 250 ms
to prove it lasts before starting a device. Explicit requests,
non-Windows thresholds and presentation code stay the same.

The change is in
`crates/div-platform/src/desktop/window_drawing/vulkan/cost.rs`.
The 25 ms rolling budget over 250 ms is equivalent to 30% of one
logical core for exclusively partial updates, or 10% for exclusively
broad updates. Raster duration measures elapsed time, so interruptions
can also count. A partial update counts as light once four samples
are present, the rolling charge is below the budget, and the latest
raster took at most 8 ms. Continuing heavy work cannot renew that
delay. After a pause a single raster taking over 8 ms and changing
at least a quarter of the window can still start preparation immediately.
The first frame remains on software.

## Local measurements before integration

In a private 4K virtual list trial, the median private working set
went from 116.7 to 40.3 MB. CPU time per update changed by
-37.9% in the short run and +21.1% after a long warmup.

The release trial used a private Windows ARM64 benchmark based on
`97b1d081` with experimental list, style, framework and software
scrolling changes. Both programs used the same client and compiler.
The only code difference between the programs was the cost decision.
Their SHA-256 prefixes were `7c00bef4f65b` and `034c824115ba`.
These are measurements of that pair. Current-branch tests are separate.

Each cell gives the original and trial medians, except for the last
column, which counts windows reporting Vulkan by the end of scrolling.
Memory is private working set in decimal MB. CPU is process time per
measured update. The time columns measure intervals between callbacks
in a hidden window at 60 Hz and 150% scale. They do not measure scanout.

| Run | Workload | Private MB | CPU ms | p95 ms | Slowest ms | MB after clearing | Vulkan count |
| --- | --- | ---: | ---: | ---: | ---: | ---: | ---: |
| Short | 1080p | 19.8 to 19.7 | 3.99 to 3.26 | 18.38 to 18.45 | 19.27 to 19.19 | 60.6 to 15.2 | 0 to 0 |
| Short | 4K document | 121.4 to 45.0 | 7.98 to 4.80 | 18.55 to 19.61 | 30.33 to 22.81 | 116.6 to 40.1 | 6 to 0 |
| Short | 4K virtual list | 116.7 to 40.3 | 8.38 to 5.21 | 18.94 to 19.75 | 28.50 to 21.48 | 116.3 to 39.0 | 6 to 0 |
| Continuous | 1080p | 123.2 to 19.8 | 3.99 to 3.21 | 18.75 to 18.61 | 26.37 to 23.04 | 115.4 to 15.2 | 0 to 0 |
| Continuous | 4K document | 120.9 to 45.1 | 5.34 to 5.64 | 18.58 to 20.04 | 29.66 to 22.65 | 116.7 to 40.1 | 5 to 0 |
| Continuous | 4K virtual list | 116.4 to 40.5 | 6.08 to 5.77 | 19.41 to 19.70 | 31.64 to 23.10 | 118.5 to 42.0 | 5 to 0 |
| Warmed | 1080p | 120.7 to 19.7 | 4.01 to 3.86 | 17.72 to 18.31 | 20.77 to 21.05 | 121.9 to 21.0 | 4 to 0 |
| Warmed | 4K document | 121.0 to 45.2 | 4.30 to 5.27 | 18.11 to 19.67 | 20.62 to 23.24 | 122.2 to 46.3 | 4 to 0 |
| Warmed | 4K virtual list | 116.8 to 40.5 | 4.62 to 5.60 | 18.70 to 19.89 | 20.05 to 23.21 | 116.9 to 39.4 | 4 to 0 |

Short used 26 warmup steps and 96 updates in six process pairs.
Continuous used two warmup steps and 360 updates in five pairs.
Warmed used 150 warmup steps and 360 updates in four pairs.
Warmup alternated logical scroll positions 36 and 123. Timed steps
advanced 12 logical pixels. Eight large jumps followed and then the
window cleared its content. The 4K virtual list had 100,000 logical
rows. The document had 300 rows. The renderer can still change during
long runs or in response to other content.

At 4K, CPU time per measured update changed by -39.8% and -37.9%
in the short document and list trials, respectively. It changed by
+22.7% and +21.1% in the warmed trials. A warmed graphics device can
use less CPU than software, and software can take longer during large
jumps. A lower working set alone does not establish a faster frame.
Counting the entire interaction, including warmup, scrolling, jumps
and clearing, the CPU changes for the same two workloads were
-25.4% and -18.0% in the short trials and
+7.5% and +0.8% in the warmed trials.
Applications that select Vulkan explicitly still get that preference.

## Branch verification

At `71dadfe97a01` with this change, passed/ignored counts were
45/0 for div-platform with default features, 101/1 with
Windows, 114/1 with Windows and Vulkan, and 255/1 for divui
with Windows. Four desktop tests passed on isolated desktops.
Clippy produced no diagnostics in the changed file. These results cover
the paths below. They do not establish release or renderer qualification.

```powershell
cargo test --release --locked -p div-platform --lib
cargo test --release --locked -p div-platform --features windows --lib
cargo test --release --locked -p div-platform --features windows,vulkan --lib
cargo test --release --locked -p divui --features windows --lib
cargo clippy --release --locked -p div-platform --features windows,vulkan --lib --tests
cargo test --release --locked -p div-platform --features windows,vulkan --test window_state
cargo test --release --locked -p div-platform --features windows,vulkan --test multi_window --test wake --test initial_scale --no-run
```

Run the last three executables on a private desktop with
`DIV_REQUIRE_DISPLAY=1`. The new cost tests include the half-window
boundary, 60 and 120 Hz updates, the first expensive frame after idle
and an expensive burst after inexpensive scrolling.

## Sources

Original Div code, tests and measurements. No new dependencies or
external source.
