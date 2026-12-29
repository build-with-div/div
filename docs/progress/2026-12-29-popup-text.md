# Text in fixed panels, 29 December 2026

## Evidence

At `4a718d5d`, [popups-v1.json](../../tests/fidelity/components/evidence/popups-v1.json)
records 72/80 closed and 0/80 open pictures exact. [states-v1.json](../../tests/fidelity/components/evidence/states-v1.json)
records 654/920 exact. The light open Dialog at rest at 1× differs in
12,250 pixels, including 8,952 outside the text boxes. The eight open
Tooltip pictures differ in 13 to 102 pixels each. Tooltip lacks the outer
shadow of the other nine panels. Both Linux recaptures matched all 160
committed Chrome RGBA hashes. In the light Popover at 1× the trigger has
636 coloured ink pixels and both lines inside the panel have zero.
The light Tooltip has 494 coloured ink pixels in its text at 1×.
The first pass's channel test cannot classify coloured text like the red
Log out action. The component measurement now compares black and white
fills separately from the untouched picture used for the hash.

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

The first rule, a visible blurred shadow on a viewport-fixed box, missed
110 of the 1,080 line measurements on Windows. The replacement in
`crates/div-paint/src/layer_text.rs` separates layer ownership from
coverage. Ordinary page text keeps its backing. Fixed boxes attached to
the viewport, top-layer boxes, filters on the backdrop, explicit hints,
active effects and composited scroll contents establish new boundaries.
An opaque background can cover the box itself or come from a filling
child. An outset shadow expands the decoration even with transparent
colour. A rounded overflow clip can separate the background from the
contents. A scroller's own shadow stays outside the scrolling contents.
The viewport still has the page backing at every scale.

The moving layers in the capture lose LCD coverage even with a solid
background. The viewport-fixed ones keep the same smoothing during and
after motion. A fade alone keeps LCD on an opaque backing.
`crates/div-engine/src/authored_source/raster_effects.rs` tracks active
effects separately from filled CSS values. Phase changes invalidate
paint even if the final sample has the same value.

At `4ddc5b87` the recorder used a transparent group around the whole
box to get grey glyphs. This could change the blending of other draws
in that box. The recorder now chooses the mask before building the web
font outline and stores the final edging with each run in the text blob.
The normal damage fingerprint includes that edging. A transparent shadow
can change just the text, with identical page pixels everywhere else.
Backdrop filters keep their LCD flag through recording and replay.

## Verification

Run `python3 tools/qualification/capture_popup_text_oracle.py --components`
on Linux with the pinned Chrome. It writes `out/popup-text/chromium-linux.json`,
`summary.txt`, `components.json` and PNGs. The page control and the subject
share a picture. A second capture with transparent text fill isolates ink
inside each text range. The neutral palette makes unequal RGB channels
evidence of LCD coverage. The popup check compares the original capture
with the saved RGBA hash before any style change. For animation cases,
capture a constant interval during playback and again one second after
the end, with and without forwards fill. The two independent captures
of 120 cases at four scales agreed byte for byte. The
[fixture](../../tests/fidelity/fixtures/popup-text-v1/chromium-linux.json)
shares 64 distinct lines and 183 distinct frames. Expanding the indices
reproduced every original value. Use `--check tests/fidelity/fixtures/popup-text-v1/chromium-linux.json`
to compare a recapture.

At `b3d935cb` the original Linux requests passed 946 tests, including
`native_opacity_lcd_text`. That revision predates the new rule and fixture.

Linux at `4ddc5b87` passed 1,013 tests. The first engine and UI command
below also included `--test native_opacity_lcd_text`. Paint and text ran
their library tests and `paint_program_replay` and `text_paint_tests`.
The renderer built successfully. All 1,080 smoothing decisions agreed.

The following checks ran on the working branch on Windows.

- `cargo test --locked -p div-paint -p div-text --lib` passed 841 tests,
  with one existing Linux-only glyph test ignored. The expanded
  `-p div-paint --lib layer_text` check passed at 1, 1.25, 1.5, 1.75 and 2×.
  It compares replay and partial raster with full frames in both directions.
- `cargo test --locked -p div-paint -p div-text --test paint_program_replay --test text_paint_tests --test recorded_font_lifetime --test recording_reuse --test backdrop_tiles --test positioned_text_blob_tests --test display_scale_tests --test shaping_tests --test shaping_advanced_tests`
  passed 228 tests.
- `cargo test --locked -p div-engine -p divui --features divui/testing --test popup_text_oracle --test animation_transform_ownership --test opacity_operation_folding --test paint_damage --test partial_raster --test text_raster_oracle --test css_animations --test composed_values_in_motion --test visual_effects_oracle`
  passed 51 tests. All 1,080 smoothing decisions agree, including 60
  finished frames checked against a fresh raster. This checks the kind
  of smoothing, leaving full-picture equality to the component harness.
- `cargo test --locked -p div-engine -p divui --features divui/testing --test targeted_sampling --test animation_effect_stack --test top_layer_paint --test popover_top_layer --test backdrop_motion --test backdrop_stylesheet --test css_animations_oracle --test partial_raster_curves`
  passed 50 tests.
- `python -B -m unittest tools/qualification/test_capture_popup_text_oracle.py tests/fidelity/components/harness/test_state_pictures.py tests/fidelity/components/harness/test_reference_harness.py`
  passed 40 tests, including classification of 12 pinned opacity pictures.

## Open

The new Linux test compares the counts of ink pixels and coloured pixels
on 24 lines over white in `fixed-solid`, `fixed-shadow` and `fixed-clear`.
Linux verification of the run masks and the comparison against
`ac63b571` are pending. Run `python3 tools/qualification/compare_popup_text.py --before BEFORE --after AFTER`
with both Linux renderers and the captured components directory.
The paint owner still needs to check partial background coverage and
nested independent layers with `capture_popup_text_oracle.py --coverage`.
The existing `native_opacity_lcd_text` test also
records differences in grey glyph pixels. The text owner needs to check
that separately from the choice of smoothing. Recheck positioning,
stacking, backgrounds and shadows, transforms, opacity, filters, overflow
and text in the census. No new qualification result yet.

## Sources

Original work. The pinned Linux Chrome 147.0.7727.50 captures, the component
evidence and the opacity fixtures in this repository supply the observations.
