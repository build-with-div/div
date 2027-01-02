# Temporary memory during text layout

2 January 2027

## Storage and invariants

The work belongs to the engine. The affected paths are under
`crates/div-text/src/shaping` and `crates/div-layout/src`.

- In `byte_offsets.rs` ASCII byte positions are already character
  positions. Other text keeps a character count and a mask of UTF-8
  continuation bytes per 64 input bytes. A glyph points to the
  containing character. The line breaker rounds up instead. The
  terminal offset works even at a block boundary. The hidden export
  in `mod.rs` lets `inline/line_breaker.rs` keep its existing interface.
- In `shaper.rs` the collector and the fallback pass use the result
  records for cluster and break flags. A duplicate glyph can mark the
  same base again. A break candidate retains the whitespace and script
  checks. Bidi controls still get zero advance.
- In `shaper/font_fallback.rs` surviving pieces go behind the pending
  inputs in the same buffer. Only the original run count is consumed.
  Reserve the output using actual replacement counts. The sort remains
  stable before reversing for right-to-left text.
- `inline/algorithm.rs` saves line information for positioned descendants
  and clamping. Ordinary text needs no table of atomic layout results.
  When every root is a flat child in its original place and the vector
  is full, the line can keep it. `opacity_groups.rs` allocates the
  ancestor set only for a group that needs it.

## Local comparison before integration

In a private Windows ARM64 trial, peak Rust bytes during shaping fell
in all 18 text cases. The median reduction on long strings was
17.7%. Initial allocation requests for 2,000 rich rows went from
1,134,191 to 955,810. The list's peak stayed at about 40.4 MB.

These are paired private client builds using `fbbc9155` with the
inline font change as the control. They are separate from this
branch's correctness checks. Both builds used the same client,
compiler and system font environment.

### Shaping only

I warmed the fonts and shaped nine strings, once as a short label
and once repeated 1,024 times. The table is for the long strings.
Each cell shows the control then the trial. Bytes are incremental Rust
requests held at the peak or when the result was returned. Three pairs
used allocation counters. Eight other pairs measured ordinary builds.
The median change in elapsed time across long strings was
-14.6%.

| String | Peak bytes | Retained bytes | Time per shape, µs |
| --- | ---: | ---: | ---: |
| latin | 1,630,395 → 1,327,219 | 975,008 → 975,008 | 6,170.1 → 5,288.0 |
| ascii | 1,605,819 → 1,319,523 | 975,008 → 975,008 | 4,888.9 → 4,165.8 |
| arabic | 1,878,255 → 1,585,895 | 962,720 → 962,720 | 5,712.2 → 5,014.6 |
| devanagari | 4,637,040 → 4,309,040 | 2,539,680 → 2,539,520 | 29,547.4 → 26,121.7 |
| cjk | 5,849,936 → 4,196,720 | 2,732,512 → 2,568,352 | 23,971.7 → 20,465.5 |
| emoji | 3,825,488 → 3,497,168 | 2,087,392 → 2,087,072 | 16,547.5 → 15,880.0 |
| mixed | 5,551,188 → 4,568,148 | 3,153,920 → 2,826,240 | 22,638.4 → 18,011.2 |
| controls | 3,513,712 → 2,733,243 | 1,996,960 → 1,669,280 | 10,923.5 → 8,795.6 |
| combining | 1,496,432 → 1,332,272 | 839,840 → 839,680 | 6,152.9 → 4,787.8 |

Short strings reduced peak bytes by a median of
14.2%. The 124-iteration timing was slower for Latin
and mixed text. A repeat rotated all nine cases over 18 pairs
with 256 warmups and 8,192 timed calls each. Elapsed time and
calling thread cycles were lower in all 162 comparisons.
Glyph, run, advance, cluster, character position and break flag hashes
matched for all 18 strings and a further 540 direction and boundary
cases. This does not compare font identity or final pixels.

I also compared the two original index functions and both new
lookups at every byte in groups containing every Unicode scalar
and in 1,536 generated strings. For 2,260,992 bytes of mixed text,
the buffer dropped from 18,087,944 to 565,264 bytes. Building that
index took less time, while a sequential scan of an already built
index took 42% longer. This small lookup cost can matter for text
that is indexed many times.

### Through the client

Ten pairs timed the first scene after setup. Two pairs counted Rust
allocation and reallocation requests from setup to first content.
Peak MB uses the whole Rust allocator, excluding native libraries.

| Rows | Requests | First scene, ms | Peak MB |
| --- | ---: | ---: | ---: |
| 5,000 plain | 516,921 → 442,916 | 85.66 → 81.37 | 23.71 → 23.71 |
| 5,000 styled | 516,956 → 442,949 | 86.15 → 86.51 | 23.72 → 23.72 |
| 2,000 rich | 1,134,191 → 955,810 | 200.73 → 192.28 | 40.40 → 40.40 |
| 100,000 virtual | 14,072 → 12,577 | 7.82 → 6.92 | 1.11 → 1.10 |
| 100,000 virtual at 4K | 21,106 → 18,574 | 9.95 → 9.02 | 1.41 → 1.41 |

For the rich list, the short 72-update run went from
0.927 → 0.926 ms at p95. I also ran 12 pairs of 1,024 scene updates
after 96 warmups. The last two columns use six pairs of native
windows with automatic renderer selection, 26 warmups and 72
updates. Window intervals are between callbacks.

| Rows | Longer scene p50, ms | Longer scene p95, ms | Window CPU, ms | Window p95, ms |
| --- | ---: | ---: | ---: | ---: |
| Plain | 0.306 → 0.305 | 0.674 → 0.700 | 3.147 → 3.364 | 18.23 → 18.25 |
| Styled | 0.316 → 0.319 | 0.679 → 0.742 | 9.549 → 9.006 | 18.36 → 18.62 |
| Rich | 0.416 → 0.418 | 0.936 → 0.946 | 4.123 → 4.666 | 18.55 → 18.59 |
| Virtual | 0.261 → 0.258 | 0.678 → 0.643 | 4.015 → 3.581 | 18.97 → 18.99 |
| 4K virtual | 0.477 → 0.485 | 1.013 → 1.040 | 9.766 → 9.440 | 19.47 → 18.98 |

The first six pairs on 2,000 rich rows showed higher CPU time
during scrolling. I repeated that case with the same two executables.
The short repeat uses the same 26 warmups and 72 updates. Warm runs
use 150 warmups and 360 updates. The count is how often CPU time
per update was lower with the change.

| Run | CPU ms | Lower | p95 ms | Private MB |
| --- | ---: | ---: | ---: | ---: |
| Short, automatic | 4.557 → 4.232 | 15/24 | 18.67 → 18.61 | 49.86 → 49.92 |
| Warm, software | 4.232 → 4.210 | 4/12 | 18.68 → 18.71 | 49.78 → 49.79 |
| Warm, Vulkan | 4.839 → 4.753 | 5/12 | 18.14 → 18.09 | 151.64 → 151.56 |
| Warm, automatic | 4.470 → 4.688 | 5/12 | 18.52 → 18.51 | 100.47 → 150.89 |

The warm automatic run ended the measured scroll using Vulkan in
five of twelve processes on each side. One additional control and
two additional trial processes used about 153 MB while still reporting
software. All other software processes were near 50 MB. The median
fell between clusters in the control and in the upper cluster in the
trial. Neither fixed renderer showed a comparable shift. These private
builds predate the separate Win32 renderer selection change.

The largest percentage increases in the longer scene p95 and
in window CPU per update occurred on Animate 100 bars (0.552 → 0.628 ms, 4 lower out of 12)
and Animate one bar (1.302 → 1.628 ms, 2 lower out of 6), respectively. Automatic renderer
selection and scheduling vary across runs. The text measurements
provide stronger evidence for the allocation changes than for any
general improvement in scrolling speed.

## Verification on this branch

I tested the changes on `bff11be4f5` using Windows ARM64, the
Vulkan Skia archive and a 4 MiB Rust test stack. The seven engine
crates passed 10,311 tests in 251 binaries, with 8
ignored. The overlapping focused run passed 2,743 tests with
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
cargo test --locked --release --no-fail-fast -p div-engine -p div-layout -p div-style -p div-paint -p div-dom -p div-compositor -p div-text --features div-compositor/vulkan --tests
cargo test --locked --release -p divui --features startup-timing --test print_oracle --test rest_pages -- --nocapture
cargo build --locked --release -p div-compositor -p components-gallery --features div-compositor/vulkan
out/cargo-lean/release/components-gallery.exe --frame-times --check
cargo test --locked --release -p div-compositor --features vulkan-win32-test --lib -- gpu::tests:: private_desktop:: --nocapture --test-threads=1
cargo clippy --locked --release -p div-style -p div-dom -p div-layout -p div-paint -p div-engine -p div-compositor -p div-text --features div-compositor/vulkan --lib --tests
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

I also ran the shaping and inline tests in the development profile.
There were 74 shaping and 304
inline passes, with 1 ignored. The separate release text suite passed
1207 tests with 1 ignored.

~~~text
cargo test --locked -p div-text --lib -- shaping:: --test-threads=1
cargo test --locked -p div-layout --lib -- inline:: --test-threads=1
cargo test --locked --release -p div-text --lib --tests --no-fail-fast
~~~

## Sources

Original work and tests in Div. No new dependencies or upstream code.
