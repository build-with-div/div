# Text in fixed panels, 29 December 2026

## Evidence

At `4a718d5d`, [popups-v1.json](../../tests/fidelity/components/evidence/popups-v1.json)
records 72/80 closed and 0/80 open pictures exact. [states-v1.json](../../tests/fidelity/components/evidence/states-v1.json)
records 654/920 exact. The light open Dialog at rest at 1× differs in
12,250 pixels, including 8,952 outside the text boxes. The eight open
Tooltip pictures differ in 13 to 102 pixels each. Tooltip lacks the outer
shadow of the other nine panels. The evidence holds hashes and counts.
The popup PNGs need recapturing.

The [25 December measurements](2026-12-25-component-state-pictures.md)
found grey text in Dialog and Popover and LCD text after removing the
shadow or removing Popover's fixed wrapper. The static reference pages
disable animations. The Dialog traces record focus and attributes with
animations disabled in Chrome 158. Div runs a second of frames. Neither
comparison measures Chrome 147 during an opening animation.

## Painting

`div-paint/src/render.rs` chooses the picture's LCD surface from the
raster configuration and the fonts and controls in use. Per-run font
edging still applies. The layer scan in `painter.rs` and the scopes in
`paint_record.rs` control whether opacity groups keep the backdrop. A
filter or mask in the layer can prevent that. A promoted transform already
has a separate scope and scrolling content can have its own recording.
Top-layer ordering by itself does not change text smoothing.

The first change in `crates/div-paint/src/layer_text.rs` extends the
transparent group to a viewport-fixed box with a visible blurred outer
shadow, including decoration reached through a transparent wrapper.
Both the parent scan and the recording use that boundary. The existing
recorded alpha layer carries the decision through replay and damage
tracking. The page and text outside the layer can still use LCD.

## Verification

Run `python3 tools/qualification/capture_popup_text_oracle.py --components`
on Linux with the pinned Chrome. It writes `out/popup-text/chromium-linux.json`,
`summary.txt`, `components.json` and PNGs. The page control and the subject
share a picture. A second capture with transparent text fill isolates ink
inside each text range. The neutral palette makes unequal RGB channels
evidence of LCD coverage. The popup check compares the original capture
with the saved RGBA hash before any style change. For animation cases,
capture a constant interval during playback and again one second after
the end, with and without forwards fill.

The following checks ran on the working branch on Windows.

- `cargo test --locked -p div-paint -p div-text --lib` passed 839 tests,
  with one existing Linux-only glyph test ignored. The expanded
  `-p div-paint --lib layer_text` check passed at 1, 1.25, 1.5, 1.75 and 2×.
  It compares replay and partial raster with full frames in both directions.
- `cargo test --locked -p div-paint --test paint_program_replay --test text_paint_tests`
  passed 66 tests.
- `cargo test --locked -p div-engine -p divui --features divui/testing --test paint_damage --test partial_raster --test opacity_operation_folding --test text_raster_oracle --test animation_transform_ownership`
  passed 35 tests.
- `python -B -m unittest tools/qualification/test_capture_popup_text_oracle.py tests/fidelity/components/harness/test_state_pictures.py tests/fidelity/components/harness/test_reference_harness.py`
  passed 38 tests, including classification of 12 pinned opacity pictures.

## Open

Chrome capture, Linux verification and before/after comparisons against
`ac63b571` are pending. The paint owner still needs to check shadow extent,
opaque coverage, clips, scroll containers, filters, transforms, animation
lifetimes and hints. The existing `native_opacity_lcd_text` test also
records differences in grey glyph pixels. The text owner needs to check
that separately from the choice of smoothing. Recheck positioning,
stacking, backgrounds and shadows, transforms, opacity, filters, overflow
and text in the census. No new qualification result yet.

## Sources

Original work. The component evidence and the pinned opacity fixtures
in this repository supply the observations for this round.
