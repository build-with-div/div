# Windows and Linux checks from the macOS work, 2 January 2027

## Shared fixes on main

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
  The counted clamp test still passes. With explicit leading, the base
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
[Second comparison](https://github.com/build-with-div/div/actions/runs/53248948330).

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
measures the two repairs on independent checkouts.

## Sources

Original work and observations from the pinned Chrome, ledger F0090.
No new dependency or upstream code.
