# Input during Windows Vulkan animation

1 January 2027. Framework track.

## Why animation delayed input

On Windows, an app with continuous animation could submit another
frame as soon as it finished the last one. With a FIFO swapchain
the window thread can then wait for a free image while input queues.

In `crates/div-platform/src/desktop.rs`, `WindowState::is_paced`
now includes the direct Vulkan path on Windows. A successful
handoff in `desktop/window_drawing/vulkan.rs` drops the software
presenter. The window keeps using the display timer after that
handoff, so the event loop can service messages until the next
deadline. If less than a millisecond remains after presentation,
`FramePacer::after_vulkan_present` in `frame_pacing.rs` allows a
millisecond for input. The resize path can still draw directly.
There is no change to the swapchain, renderer selection or public API.

## Local application measurement

This private measurement used Windows 11 ARM64, an NVIDIA RTX
Spark N1X, a 60 Hz display and a 1280 × 900 logical window at 150%.
A CSS animation ran continuously below the initial viewport.
Both builds used `97b1d081` with the same local table and path
damage changes, the same Vulkan Skia archive, compiler, application
and event logging. Only the three platform changes above varied.

The optimized cases used the dependency settings in the minimal
Div template, with debug assertions and overflow checks enabled.
The application remained unoptimized. Each test used fresh processes
on an isolated desktop, in alternating order. The Vulkan case
requested Vulkan from startup and sent 132 wheel events per run
in three pairs. The automatic cases sent two bursts of 60 events
in four pairs, or 40 events in three pairs for the unoptimized
builds. They show the second burst, after Vulkan was active.

Each burst posted one wheel step per refresh, reversing direction
after five steps. Wheel time runs from posting the message to the
next `Presented` callback after delivery. Several inputs can share a
presentation. Move time includes a synchronous same-monitor
`SetWindowPos` and a follow-up message after the burst. These
measure window response, without measuring physical scanout or
human drag latency. Values are medians across processes, including
the medians of within-process 95th percentiles. All times are ms.
Memory is the private working set after the burst in decimal MB.
CPU is in units of one logical core during the burst.

| Build and selection | Presents/s | Interval p95 | Wheel | Wheel p95 | Move | Move p95 | MB | CPU |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| Optimized, Vulkan before | 59.9 | 20.1 | 23.3 | 30.8 | 50.1 | 53.4 | 137.0 | 0.56 |
| Optimized, Vulkan after | 59.9 | 20.1 | 14.1 | 23.4 | 1.7 | 9.5 | 136.6 | 0.62 |
| Optimized, auto before | 59.9 | 19.7 | 24.0 | 30.7 | 50.1 | 53.6 | 134.9 | 0.56 |
| Optimized, auto after | 59.9 | 20.1 | 12.8 | 22.5 | 1.3 | 9.9 | 134.8 | 0.58 |
| Unoptimized, auto before | 8.2 | 167.1 | 100.7 | 206.9 | 117.7 | 153.8 | 133.4 | 1.03 |
| Unoptimized, auto after | 8.7 | 129.6 | 93.9 | 157.1 | 23.8 | 60.3 | 132.8 | 0.98 |

The improvement is in response time. Median CPU use rose slightly
in the optimized runs. Unoptimized scrolling remained slow. The
measurement does not establish results on other devices or refresh
rates. The private program is unnecessary for the tests below.

## Checks in this worktree

I ran the following tests with this change on `32d17c7580`.
Without a root node, the two window fixtures in
`crates/div-platform/tests/wake.rs` and `multi_window.rs` failed
during accessibility initialization on this machine, before the
window assertions. This reproduced on unmodified `97b1d081`.
Both fixtures now return an initial tree with a focused window root.
The wake and window assertions are unchanged. The wake test uses
software. The multi-window test selects the automatic backend.

The frame pacing tests cover fast presentations at 60, 144 and
240 Hz, and recovery from a missed deadline. The Windows tests
ran on private desktops. All four Windows integration tests passed.
Clippy reported no findings on changed lines.

| Library and features | Passed | Ignored |
| --- | ---: | ---: |
| div-platform, default | 45 | 0 |
| div-platform, Windows | 101 | 1 |
| div-platform, Windows and Vulkan | 111 | 1 |
| divui, Windows | 244 | 1 |

These runs overlap. Each row is a separate configuration.

```text
cargo test --release --locked -p div-platform --lib
cargo test --release --locked -p div-platform --features windows --lib
cargo test --release --locked -p div-platform --features windows,vulkan --lib
cargo test --release --locked -p divui --features windows --lib
cargo test --release --locked -p div-platform --features windows,vulkan --test window_state --test multi_window --test wake --test initial_scale
cargo clippy --release --locked -p div-platform --features windows,vulkan --lib --tests
```

## Sources

Original work and tests in Div. No new dependencies or upstream code.
