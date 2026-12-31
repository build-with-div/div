# Windows software presentation, 31 December 2026

## One frame and a reusable buffer for a few rows

The software compositor keeps the last RGBA frame so that the next
drawing can reuse its pixels. The Windows presenter used to keep a
second bitmap in the window system's pixel format and fill it on
every presentation. At 3840 × 2160 that bitmap alone needs
33,177,600 bytes.

For a Win32 window of at least 262,144 physical pixels,
`crates/div-platform/src/desktop/windows_dib.rs` uses at most
1 MiB to convert and transfer rows at a time. Each band is a top-down
32-bit bitmap sent to the client area with `SetDIBitsToDevice`.
Only a window that still has the preceding frame at the same size can
use a partial update. The first frame, an unknown region, a size
change or a dropped frame can require the whole image. More than 64
rectangles trigger a full transfer. The presenter checks the entire
list before its first write and switches to one full transfer if the
clipped areas add up to at least the area of the window.

An error during a transfer can leave the window
partially drawn. In that case `desktop.rs` immediately presents the
entire frame through the ordinary software surface and keeps using it
for that window.

Smaller windows and the other desktop platforms continue to use their
existing surfaces. The conversion in `damage.rs` checks the frame
dimensions, stride and storage once and converts a row at a time.
Each 0RGB word has a zero high byte. Clipped rectangles stay within
the frame. A surface that needs the complete image still receives it.
For buffers of age one or two, the damage history can take ownership
of the last region when it drops the pixels.

## Measurement

The starting revision for the three-way comparison was `230518442e`.
The paired measurements used `f5bff8e56d` with and without the
presenter changes. The four changed files matched `745f671a25` byte for
byte. The parent at submission was `682e3b7d22`. These are local
measurements of the stated revisions.

The probes used release builds on Windows ARM64 at 150% display scale.
The windows were hidden. MB are decimal. Private means the private
working set, resident means the whole working set, and committed
includes pages that need not be resident. Each entry is the median
across processes. The order reversed on consecutive repetitions.

### One frame followed by two seconds at rest

The three columns within each cell are the starting build, the version
with the earlier software compositor change, and the latter with this
presentation change. Headless uses 1000 × 800 pixels. Windows uses
1500 × 1200. Automatic selection chose software in all these runs.
There were eight repetitions per headless case and six per window case.

| Case | Private MB | Committed MB | Resident MB |
| --- | ---: | ---: | ---: |
| Headless | 8.77 → 5.55 → 5.55 | 10.01 → 6.79 → 6.78 | 26.16 → 22.85 → 22.86 |
| Headless, mixed text | 11.33 → 8.12 → 8.12 | 12.65 → 9.43 → 9.43 | 29.84 → 26.57 → 26.59 |
| Software | 24.52 → 17.29 → 11.14 | 25.96 → 18.73 → 12.56 | 48.36 → 41.04 → 34.85 |
| Automatic selection | 24.51 → 17.30 → 11.14 | 25.96 → 18.74 → 12.56 | 48.34 → 41.05 → 34.85 |

### First redraw after a pause

A local copy of the rest probe alternated the background of an 80 × 32
logical pixel box between red and blue. It checked a pixel in the box
and compared the reported damage area on all six changes. It requested
gaps of 700 and 55 ms in three successive pairs. The tables from here on
compare before → after this presentation change alone. Each process
contributed its median of three redraws per gap. There were six pairs
of processes at each size. Total time starts with the style change and
ends after presentation. It includes the probe's checks.

| Size and gap | Private MB before | Private MB after | Present, ms | Render and present, ms |
| --- | ---: | ---: | ---: | ---: |
| 1500×1200, 700 ms | 17.66 → 11.51 | 17.74 → 11.59 | 3.02 → 0.23 | 3.94 → 1.31 |
| 1500×1200, 55 ms | 17.74 → 11.59 | 17.74 → 11.59 | 2.91 → 0.20 | 3.80 → 1.10 |
| 3840×2160, 700 ms | 69.61 → 37.48 | 69.69 → 37.56 | 9.05 → 0.24 | 9.71 → 1.33 |
| 3840×2160, 55 ms | 69.69 → 37.56 | 69.69 → 37.57 | 9.99 → 0.21 | 10.83 → 1.19 |

### While active

The unmodified rest probe ran six pairs of processes per activity. It
recorded process cycles from the first presentation to the reading at
two seconds. Frame intervals span the first to the last presentation.
Memory is from the final reading. The short hover transition had time
to finish. Scrolling and repeated redraws were ongoing. The rest
probe's animation flag redraws unchanged content. Every run checked
the backend and the count of presentations.

| Activity | Private MB | Million cycles per frame | Frame interval, ms | Rust allocations per frame |
| --- | ---: | ---: | ---: | ---: |
| Hover | 17.67 → 11.51 | 10.28 → 4.48 | 16.62 → 16.42 | 210.22 → 208.10 |
| Scroll | 23.13 → 16.96 | 22.84 → 22.08 | 16.56 → 16.56 | 739.10 → 729.10 |
| Unchanged redraw | 17.29 → 11.14 | 8.28 → 1.56 | 16.66 → 16.65 | 1.02 → 0.03 |

A second probe measured rendering and presentation for scrolling at
both window sizes and for repeated unchanged redraws at 1500 × 1200
across twelve pairs. It checked damage area, size and an RGBA
sample grid at intervals of 31 × 17 pixels on every common frame.
Consecutive samples changed on every scroll. Repeated drawings of the
same content had identical samples and zero damage after the first
frame. The probe dropped the first four frames for timing. It took
each frame's sum before computing the median and p95. The cycle counts
and frame intervals span the whole activity after the first presentation.

| Activity | Private MB | Render, ms | Present, ms | Together, ms | Together p95, ms | Million cycles per frame | Frame interval, ms |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| Scroll | 23.13 → 17.00 | 6.50 → 6.20 | 1.16 → 0.47 | 8.01 → 6.70 | 11.61 → 10.85 | 23.52 → 20.14 | 16.57 → 16.56 |
| Scroll 4K | 75.14 → 43.08 | 13.21 → 13.74 | 5.61 → 1.61 | 19.25 → 15.58 | 22.87 → 19.69 | 53.22 → 43.19 | 19.67 → 16.69 |
| Unchanged redraw | 17.31 → 11.14 | 0.12 → 0.12 | 2.72 → 0.004 | 2.81 → 0.12 | 4.57 → 0.18 | 9.50 → 1.80 | 16.65 → 16.65 |

### Moving a small box

A third probe moved an 80 × 32 logical pixel box four logical pixels
per frame using a CSS translation. In each of twelve pairs of runs
at each size, it checked the box position along both axes, the pixels
it left behind and the same sample grid. Consecutive frames differed.
The recorded damage covered 6,760 pixels on each move. The render time
includes the style edit and the probe's checks. The timings use the
same frame selection as above.

| Size | Private MB | Render, ms | Present, ms | Together, ms | Together p95, ms | Million cycles per frame | Frame interval, ms |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| 1500×1200 | 17.82 → 11.86 | 1.18 → 1.18 | 2.70 → 0.21 | 3.88 → 1.40 | 5.17 → 1.79 | 11.56 → 4.91 | 16.66 → 16.65 |
| 3840×2160 | 69.95 → 37.68 | 1.12 → 1.41 | 6.97 → 0.21 | 8.16 → 1.63 | 11.90 → 2.10 | 24.38 → 5.52 | 16.59 → 16.60 |

### Interpreting the results

At 1500 × 1200, replacing a 7.2 MB bitmap with a 1 MiB transfer
buffer accounts for almost the entire drop in private memory at
rest. The presenter still has to read and convert every pixel for
a full-window update. A small change can require only a few rows.

During 4K scrolling the private working set fell by 42.7%. The
median rendering time went from 13.21 to 13.74 ms, including
11.12 to 11.60 ms in raster work. Presentation went from
5.61 to 1.61 ms. The combined median improved in 12 of the
twelve pairs. The combined p95 was 19.69 ms. A 60 Hz display
allows about 16.67 ms for a frame. These hidden-window timings
end with submission to Windows and cannot measure when the
monitor lights up.

The moving box reported damage to 6,760 of 8,294,400 pixels at 4K.
On that case the median cost of drawing, including the probe's
checks, rose from 1.12 to 1.41 ms. Presentation fell from
6.97 to 0.21 ms. The complete frame took 80.0% less time
at the median and 82.4% less at p95. The interval stayed near
16.6 ms because the display paced both versions.

The laptop was shared. In two shorter trials at 1500 × 1200
before the limit on rectangle count, the combined median rose
4% over four repetitions and fell 24% over six. The tables use
the longer run on the final change. A 256 KiB limit saved
another 0.75 MiB but increased transfer time at both sizes.

## Verification

The original real-surface test produced frames at a fixed 1.0 scale.
The window rejected those frames on this 1.5 scale desktop. Applying
only the test scale correction to the original presenter made all
four surface cases pass. The test in
`crates/div-platform/src/present_tests.rs` now uses the window's scale.

The real-window test ran on a separate Windows desktop without
switching the active desktop. At 480 × 300 it checked five poisoned
software buffers, four OpenGL back buffers and both software fallback
paths. All readbacks matched. A larger window exercised five transfers
including a clipped update, empty damage and unknown damage. The test
forced a failure after the first band of the next full update and
checked every pixel in the fallback surface on that frame and the
one after it. A separate 733 × 803 memory surface checked the bands
pixel by pixel, including untouched areas, padded rows and the last
short band.

```powershell
cargo test --locked --release -p div-platform --features windows --lib
cargo test --locked --release -p div-platform --lib
$env:DIV_T2_EXPECT = 'software,auto'
cargo test --locked --release -p div-platform --features windows --lib present_tests -- --ignored --nocapture
cargo clippy --locked --release -p div-platform --features windows --lib --tests
cargo test --locked --release -p divui --features startup-timing --test rest_memory --test rest_pages --no-run
```

A unit test checks that the presenter chooses between a partial
transfer and a full one before writing any pixels. It covers repeated
regions, saturated coordinates, empty damage and both sides of the
limit on the rectangle count.

The Windows library passed 99 tests with the one ignored test run
separately. The headless library passed 45. Clippy completed with
existing warnings. The RGBA frame from `rest_memory --measure --seven`
and 93 pages from `rest_pages` matched the earlier
Div output. The probes and these checks cover selected cases. They
do not constitute a renderer census.

## Sources

Original work on the Div software presenter, tests and local probes.
The Windows implementation uses the Win32 specifications for client
device contexts and device-independent bitmaps.
No new dependencies.
