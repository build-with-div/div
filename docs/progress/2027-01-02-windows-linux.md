# Windows and Linux checks from the macOS work, 2 January 2027

## Shared fixes on main

[Linux Chrome 147.0.7727.50](https://github.com/build-with-div/div/actions/runs/53239051291)
gave the same results twice. [The recording](../../tests/fidelity/fixtures/line-and-control-v1/linux.json)
is independent of Div. On Windows ARM64, running the new tests on
`0e2f7de3` reproduced all three problems. On `6f3e103c` all three passed.

- **Inline layout, #283.** In `div-layout/src/inline/algorithm.rs`,
  an unclamped line uses the height and exported base baseline of
  the whole ruby fragment. Normal lines use the line metrics for both
  levels. The old measurement stopped at the base and used the fractional
  bottom of a text fragment for the annotation. All 40 Ahem cases
  match in layout units, including the annotation itself. For example,
  18px at 125% takes 23 device pixels plus 11, or 27.2 CSS pixels.
  The counted clamp test still passes.
- **Paint, #284.** In `div-paint/src/painter.rs`, keep non-negative
  stacking entries until after the outline. A scrolling box restores
  its content clip and translation for those entries. The bar and
  outline stay fixed. Of 60 checks, 39 failed before and none after.
  These compare order over the child and scrollbar. They do not
  establish the shape of the automatic focus ring.
- **Native controls, #285.** In `div-paint/src/spin_button.rs`, a
  nonempty search input now shows its clear button on hover as well
  as focus. Leaving before focus hides it. Empty, disabled and read-only
  inputs stay clear. The existing press and click path in
  `divui/src/search_field.rs` already focused and cleared the field.
  The public input tests also cover the emitted events.
  In the four search crops in `native-popups-v1/spins-linux.json`,
  Chrome's blue gradient still differs from the monochrome cross.
  The test checks the ink on each scanline and compares the rest
  exactly. It reports the nine rows of differing artwork separately.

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

On Windows ARM64 all 16 tests in the seven programs below passed.
The six engine packages had 10,286 passes and 10 ignored tests.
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
No physical GPU reset was induced.

On a 60 Hz NVIDIA RTX Spark N1X, both release components galleries
opened and drew after resize on isolated desktops. I also repeated
the [January pacing measurement](2027-01-01-windows-pacing.md)
with the same private animated Fluent gallery and optimized dependencies.
The app reported a switch from software to Vulkan in all three processes.
Each delivered all 132 wheel messages and kept presenting after 12 resizes.

| Median per process | Presentations/s | Wheel to presentation (ms) | Move (ms) |
| --- | ---: | ---: | ---: |
| 1 | 60.05 | 14.73 | 1.28 |
| 2 | 60.01 | 13.75 | 0.95 |
| 3 | 59.98 | 12.87 | 0.99 |

The 1280 × 900 logical client ran at 150%. These are application
callbacks, not physical scanout measurements. The public gallery
commands below exercise startup and drawing. They do not reproduce
the private event log.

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
Keep focused checks separate from those diagnostic comparisons.

## Sources

Original work and observations from the pinned Chrome, ledger F0090.
No new dependency or upstream code.
