# Windows and Linux checks from the macOS work, 2 January 2027

## Shared fixes based on main

[Linux Chrome 147.0.7727.50](https://github.com/build-with-div/div/actions/runs/53239051291)
gave the same results twice. [The recording](../../tests/fidelity/fixtures/line-and-control-v1/linux.json)
is independent of Div. On Windows ARM64, running the new tests on
`0e2f7de3` reproduced all three problems. On `6f3e103c` all three passed.

- **Inline layout, #283.** In `div-layout/src/inline/algorithm.rs`,
  an unclamped line with normal leading uses the height of the whole ruby
  fragment and the baseline of its base. Normal lines use the line metrics for both
  levels. The old measurement stopped at the base and used the fractional
  bottom of a text fragment for the annotation. All 40 Ahem cases
  match in layout units, including the annotation itself. For example,
  18px at 125% takes 23 device pixels plus 11, or 27.2 CSS pixels.
  The line-clamp test still passes. With explicit leading, the base
  strut can already fit the annotation. In a level made of inline blocks,
  the box edge determines its extent. The strut's descent would leave
  a gap between the levels.
- **Paint, #284.** In `div-paint/src/painter.rs`, keep non-negative
  stacking entries until after the outline. A scrolling box restores
  its content clip and translation for those entries. The bar and
  outline stay fixed. Of 60 checks, 39 failed before and none after.
  These compare order over the child and scrollbar. They do not
  establish the shape of the automatic focus ring. Another test scrolls
  a positioned box into and out of a rounded clip and checks that
  the outline stays in place. A positioned grandchild clipped along
  one axis can cover the outline along the visible axis. The Linux
  list-box focus ring now matches exactly. `ua_gaps.rs` no longer
  exempts it. The [first Linux run](https://github.com/build-with-div/div/actions/runs/53244652730)
  caught the obsolete exception. The [rerun](https://github.com/build-with-div/div/actions/runs/53246167640)
  passed all 33 tests in the 11 focused programs on `fc2d24bf`.
- **Native controls, #285.** In `div-paint/src/spin_button.rs`, a
  nonempty search input now shows its clear button on hover as well
  as focus. Leaving before focus hides it. Empty, disabled and read-only
  inputs stay clear. The existing press and click path in
  `divui/src/search_field.rs` already focused and cleared the field.
  The public input tests also cover the emitted events.
  In the four search crops in `native-popups-v1/spins-linux.json`,
  Chrome's blue gradient still differs from the monochrome cross.
  The test compares the silhouette at every pixel of the seven
  visible columns (red channel below 176 on white) and every byte
  outside them. Nine rows still differ in RGB. Insetting the strokes
  by half their width keeps their tips inside the icon.

On Windows ARM64, `cargo test --locked --no-fail-fast -p div-layout
-p div-paint -p div-engine` at `6f3e103c` passed 8,559 tests and ignored
nine. The rerun on `6a146126` passed 8,562 with nine ignored.
At `1bbfbd1a` all seven tests in `line_and_control` passed,
including the three cases added after the first comparison.
The Windows ABI check passed 165 symbols, 41 C examples and 35 C++
checks (`cargo build --locked -p div-ffi`, then
`python tools/ffi/verify_abi.py --library <target>/debug/div_ffi.dll`).
The generated style inventory counts a method named `stroke_width`
as a CSS field access. The search painter now reuses its local width
for the stroke and inset. This keeps the CSS inventory accurate.

Reproduce with the pinned Linux browser, Pillow 12.2.0 and the
platform feature for the current machine. Use `linux,testing` on Linux.

```sh
python tools/qualification/capture_line_and_control_oracle.py --chrome out/chrome-linux64/chrome --output out/linux.json
git diff --no-index tests/fidelity/fixtures/line-and-control-v1/linux.json out/linux.json
cargo test --locked -p divui --features windows,testing --test line_and_control --test ruby_clamp --test native_popups_draw --test form_extras_oracle
```

## Separate verification of [#287](https://github.com/build-with-div/div/pull/287)

These measurements use the macOS branch at `6957c9ed`, checked out
separately. Its shared changes were absent from the main checkout
used for the fixes above.

### Shared behavior, #280

On [Linux x64](https://github.com/build-with-div/div/actions/runs/53239051291/job/164869796427)
the same seven programs passed all 16 tests and the engine packages
passed 10,294 with four ignored. This job lacked xprop for the separate
X11 commands. The [rerun](https://github.com/build-with-div/div/actions/runs/53241675432)
uses `021b9fe5` and adds x11-utils and dbus-x11. The full UI suite
under Xvfb, Openbox and a session bus passed 1,660 with 12 ignored.
Use `linux,testing` on Linux. The two standalone X11 programs in the
same job lacked libxkbcommon-x11-0. See #281 below.

On Windows ARM64 all 16 tests in the seven programs below passed.
The six engine packages had 10,286 passes and 10 ignored tests.
The full UI suite passed 1,640 with 20 ignored, including doctests.
The checks cover partial selection, the local date seed, absolute
font sizes in calc(), list-box focus, text-area paging and scaled
native controls. In a separate visual check at 125%, 150% and 200%,
an italic selection changed color at its highlight edge, the focus
ring surrounded the list including its scrollbar, the RTL thumb
started on the right and the textarea grip stayed in the bottom corner.

```sh
cargo test --locked --no-fail-fast -p divui --features windows,testing --test text_selection_oracle --test text_control_selection --test date_fields_oracle --test ua_defaults_oracle --test ua_form_controls_oracle --test text_control_oracle --test native_control_scales
cargo test --locked --no-fail-fast -p div-style -p div-dom -p div-layout -p div-paint -p div-engine -p div-text
cargo test --locked --no-fail-fast -p divui --features windows,testing
```

For a separate integration check I combined `e2e18d19` and `b9b53690`
locally with the two feature guards, the grip correction and its
125% test. The same Windows commands passed 10,289 engine and
1,648 UI tests, with 10 and 20 ignored respectively. All 44 tests
across the seven focused programs, the four from the first section
and `mac_scrollbars_oracle` passed. The three desktop test binaries
also passed on isolated desktops after correcting the path to the
local launcher.

### Window drawing, #281

On Windows ARM64 the compositor passed 25 tests without Vulkan and
31 with it. The platform library passed 101 and 111 respectively,
with one ignored in each configuration. The recovery tests exercise
a lost device, the limit of one replacement and fallback to software.
No physical GPU reset was induced. Linux x64 passed 23 and 29 compositor
tests and 105 and 115 platform tests, each platform run ignoring one.

On a 60 Hz NVIDIA RTX Spark N1X, both release components galleries
opened and drew after resize on isolated desktops. I also repeated
the [January pacing measurement](2027-01-01-windows-pacing.md)
with the same private animated Fluent gallery and optimized dependencies.
This first check went straight to the wheel burst after moving the
window into place. All three processes switched from software to Vulkan.
Each delivered all 132 wheel messages and kept presenting after 12 resizes.

| Median per process | Presentations/s | Wheel to presentation (ms) | Move (ms) |
| --- | ---: | ---: | ---: |
| 1 | 60.05 | 14.73 | 1.28 |
| 2 | 60.01 | 13.75 | 0.95 |
| 3 | 59.98 | 12.87 | 0.99 |

After the Windows transfer changes landed on `main`, I repeated the
checks at `021b9fe5`. The Windows Vulkan library passed 114 tests
with one ignored. The three native tests exited successfully on
isolated desktops. Automatic selection also reached Vulkan. The
initial three Vulkan runs still presented at 59.83/s, but the median
move took 4.04 ms. Three alternating pairs with this short startup
gave 2.61 ms on each revision.

I then used the full 1 January sequence with both builds, including
the initial idle period and 132 window moves before the 132-message
wheel burst. Nine fresh processes per build ran in alternating order.
Each delivered all 132 messages. Values below are medians across
processes. The last column measures the 132 moves after the burst.

| Revision | Presentations/s | Wheel to presentation (ms) | Move (ms) |
| --- | ---: | ---: | ---: |
| main `8be26963` | 59.94 | 15.08 | 2.33 |
| #287 `021b9fe5` | 59.98 | 14.88 | 2.14 |

Neither median reached the historical 1.7 ms. This comparison found
no slowdown relative to the current main. The 95th percentiles of
move time were 11.20 and 10.99 ms respectively. The 1280 × 900
logical client ran at 150%. These measurements stop
at the application callback before physical scanout. The public gallery
commands below exercise startup and drawing. They do not reproduce
the private event log.

The non-Vulkan test build of `div-compositor` in #287 warns that
`GpuPreference` and `WindowFrame` are unused. I tested the same
configuration guard as their re-export in a separate build.
On Windows this removed both new warnings, leaving the four already
in the main compositor test build. On [Linux](https://github.com/build-with-div/div/actions/runs/53246167640/job/164892603259)
the corrected compositor emitted no warnings and the platform test
build had the same six as `fc2d24bf`. The compositor passed 23 and 29
tests, and the platform passed 105 and 116, with one ignored per
platform build. The same Linux run verified `multi_window`, `wake`
and `x11_focus` on unmodified `021b9fe5` with Xvfb, Openbox, xdotool
and libxkbcommon-x11-0. `window_state` applies to Windows only.

```sh
xvfb-run -a tools/platform/x11_window_manager.sh env DIV_REQUIRE_DISPLAY=1 cargo test --locked -p div-platform --features linux,vulkan --test multi_window --test wake
xvfb-run -a tools/platform/x11_window_manager.sh env DIV_X11_INPUT=1 cargo test --locked -p divui --features linux,testing --test x11_focus
```

```sh
cargo test --locked -p div-compositor
cargo test --locked -p div-compositor --features vulkan
cargo test --locked -p div-platform --lib --features windows
cargo test --locked -p div-platform --lib --features windows,vulkan
cargo test --locked -p div-platform --features windows,vulkan --test window_state --test multi_window --test wake
DIV_RENDERER=vulkan cargo run --locked --release -p components-gallery --features windows
DIV_RENDERER=processor cargo run --locked --release -p components-gallery --features windows
```

### Chrome comparison, #282

The [macOS branch run](https://github.com/build-with-div/div/actions/runs/53236122954)
uses `1081df46`. The [shared fixes run](https://github.com/build-with-div/div/actions/runs/53239817785)
uses `6f3e103c`. Both use the workflow's December baseline.
The [main comparison](https://github.com/build-with-div/div/actions/runs/53244796176)
uses `8be26963`. Run `gh workflow run alpha-comparison.yml --ref <branch>`
for each source. The comparison is diagnostic. The ownership errors in
the reports remain open and the runs do not qualify the renderer.

The first Windows and Linux PR run changed 12 of 28,224 frames.
Three pages moved further from Chrome at every scale. Nine exact
frames were lost. In `6a146126` the one-axis clip fix addresses
`css_overflow/clip-003`, and retaining explicit line height addresses
`css_overflow/line-clamp_line-clamp-026`. In `1bbfbd1a` measuring inline
blocks to their edges addresses `css_break/ruby-003`. All three
have new public API regression tests.
The [second comparison](https://github.com/build-with-div/div/actions/runs/53248948330)
at `1bbfbd1a` had no changed Div frames.

The initial macOS report failed its oracle identity check. The macOS
process cleanup change in `tools/accountability/run_all_pixel_comparisons.py`
changed the capture script hash. Three Chrome frames also differed.
The raw frames helped locate the grip issue below, but the rejected
comparison supplies no paired totals.

Five 125% frames in `css_overflow` moved further away on the macOS
branch. They are `scrollbar-gutter-002`, `scrollbar-gutter-003`,
`scrollbar-gutter-rtl-002`, `scrollbar-gutter-vertical-lr-002` and
`scrollbar-gutter-vertical-rl-002`. Each had 84 different pixels, from 80 before
(66 for RTL). In `div-paint/src/resizer.rs` the 1.25-pixel stroke
and inset rounded down to one. Rounding up to two matches both
[Chrome crops](https://github.com/build-with-div/div/actions/runs/53245237501)
on Windows. On each system the separate fix passed the existing
grip test, nine native clipping tests, and 15 tests in
`native_control_scales`, `native_popups_draw` and `mac_scrollbars_oracle`.
[Group 3 recheck](https://github.com/build-with-div/div/actions/runs/53247231694)
measured the two repairs on independent checkouts. The five
125% cases then differed by 0, 0, 0, 0 and 14 pixels respectively.

### Full comparisons

The [separate corrected run](https://github.com/build-with-div/div/actions/runs/53253586947)
tested `b9b53690` with the GPU guards, the grip correction and a common
capture driver ([`d01e8ac3`](https://github.com/build-with-div/div/commit/d01e8ac31e5d23c22bec613242083c96ae54e1da)).
In each disposable diagnostic worktree
`tools/qualification/alpha_comparison.py` installed the browser harness
from the pinned December source before the renderer build. The harness
diff accompanies the registration diff. The comparator still rejects
a different browser image, identity or raster configuration.
The first use of this pin was in the separate diagnostic branch.
The qualification runner is unchanged.

To reproduce that run, use a dedicated Linux checkout with the workflow's
pinned Chrome, toolchain and Skia flags. Fetch the test revision by its
full ID. Its tree differs from `b9b53690` only in the three files below.
Use a fresh checkout for each group, setting `group` to 0 through 6.

```sh
group=0
revision=d01e8ac31e5d23c22bec613242083c96ae54e1da
git fetch origin "$revision"
git switch --detach "$revision"
git diff b9b53690 "$revision" -- crates/div-compositor/src/gpu.rs crates/div-paint/src/resizer.rs tools/qualification/alpha_comparison.py
python3 tools/qualification/census_lock.py run --wait --write-dir out -- \
  python3 tools/qualification/alpha_comparison.py --candidate "$revision" --group "$group"
```

| Revision | Main CSS / 23,728 | Grid / 4,212 | Dialog / 284 | Further from Chrome / 28,224 |
| --- | ---: | ---: | ---: | ---: |
| 1 January `37167f8a` | 22,838 | 3,699 | 234 | 0 |
| main `8be26963` | 22,836 | 3,699 | 234 | 0 |
| Windows and Linux `1bbfbd1a` | 22,838 | 3,699 | 234 | 0 |
| Separate corrected macOS code `d01e8ac3` | 22,848 | 3,699 | 234 | 0 |
| Combined trial `7b5bff17` | 22,849 | 3,699 | 234 | 0 |

Each row compares against `ca2dacb8` built and measured in the same run.
The corrected macOS code improved all 15 changed frames, gaining 11
exact matches and losing none. Four still differ. The vertical-rl
case has 14, 20 and 30 differing pixels at 125%, 150% and 200%,
and `scrollbar-gutter-003` at 200% retains 800. The source is the
overflow suite's resizable boxes. The count includes all residuals.

Between independent runs Chrome varied on
`css_overflow/overflow-replaced-element-002-ref`. Relative to main
the variation affected two frames on `1bbfbd1a`, one on `d01e8ac3` and
two on `7b5bff17` (1× and 2×).
The Div hashes on those frames were identical. This accounts for
the different exact totals despite unchanged Div frames on
`1bbfbd1a`. Recheck each run independently with
`python tools/site/paired_support.py --artifacts out/measurements --candidate <full-sha> --date 2027-01-02 --output out/checked`
after downloading its seven comparison artifacts.

## Updated #287 and combined trial

In [`56e57ac9`](https://github.com/build-with-div/div/commit/56e57ac9),
#287 adopted the two guards and rounded the grip's stroke and inset up.
It also put light strokes over dark ones and changed how Mac scrollbar
widths round. The Windows and Linux widths still round to the nearest
pixel. The trial combined `a83a1fd1` with `74fb3213` in a disposable
checkout, keeping the general outline order and the exact list-box test.
The new test in `line_and_control` checks every RGB channel of both
15 × 15 grip crops at 125% against the Linux recording (F0090).

[Linux x64](https://github.com/build-with-div/div/actions/runs/53269523368)
and Windows ARM64 passed the 44 tests in the 12 focused programs at
`dc1acfef`. Use the seven tests from #280, the four from #283–285 and
`--test mac_scrollbars_oracle` in one invocation. For the remaining rows,
run the commands for #281 above and
`cargo test --locked -p div-engine --test native_resize_control_clip`.
The platform library ignored one test in each configuration.

| Combined trial | Windows ARM64 | Linux x64 |
| --- | ---: | ---: |
| `cargo test --locked -p div-paint --lib resizer::` | 2 | 2 |
| Native clipping | 9 | 9 |
| Compositor without / with Vulkan | 25 / 31 | 23 / 29 |
| Platform without / with Vulkan | 101 / 114 | 105 / 116 |

On Windows the broader filter `cargo test --locked -p div-paint resizer`
ran four tests, including the two grip recordings. The combined Linux
job also exercised the X11 windows. On `a83a1fd1` alone it repeated the
two grip tests, nine clipping tests, both compositor configurations
and the 15 native control and scrollbar tests. All passed.

The [full combined trial](https://github.com/build-with-div/div/actions/runs/53269866515)
at `7b5bff17` adds the common capture driver to `dc1acfef`.
The same 15 frames improved by the same amounts as on `d01e8ac3`.
Against `8be26963`, comparing per-frame hashes found exactly 15 changes
to Div's pixels, all closer to the same Chrome pixels. Four expanded
reports still flag unowned residuals. These are diagnostic counts.

For the paired Linux comparison, `tools/qualification/alpha_comparison.py`
accepts the baseline capture script and the reviewed macOS cleanup
revision. For the latter it installs the baseline script in the
disposable worktree and records the diff before building. Any other
revision stops the comparison for review. Browser identity, image
and raster comparisons still run. All six tests passed with
`python -m unittest tools.site.test_paired_support tools.site.test_support_matrix`.

## Integration with main

Merge `258fe820` brings in #290 and #287 through `dd6e1fde`. The GPU
guards and grip corrections are inherited from main. The Windows and
Linux changes add the Linux recording, the exact RGB regression test
and the paired capture check described above. At `bf656d8d` the
integrated Windows ARM64 build passed all 44 focused UI tests. The
platform test ledger, generated notices, style inventory, repository
audit and Linux release source check passed. For the final Linux
comparison use `gh workflow run alpha-comparison.yml --ref parity/windows-linux`.
A PR-triggered run of the workflow measures the merge base. The
manual run measures the head of this branch.

## Sources

Original work and observations from the pinned Chrome, ledger F0090.
No new dependency or upstream code.
