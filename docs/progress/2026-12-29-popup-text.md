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
That check found grey smoothing on 264 visible lines in the nine
shadowed panels, including Log out. Tooltip's eight lines use LCD.
The Edit label beside the Menubar trigger also uses LCD. Text hidden
by the Context Menu cannot be distinguished from the panel above it
in their overlapping rectangles.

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
An opaque fill, including a repeating gradient with opaque stops, can
cover just the text inside a larger transparent wrapper. A child 48 pixels
tall covers the line in the probes. Reducing it to 32 cuts through the
line and loses LCD. The recorder follows unbacked text bounds through
anonymous boxes and stops at independent layers.

A nonempty outset shadow matters even with transparent colour or
negative spread. A shadow on a child that fills the entire backing also
loses LCD. The smaller decorated boxes in the capture keep their parent's
opaque backing. A rounded overflow clip can separate that backing from
the contents. A scroller's own shadow stays outside the scrolling contents.
Nested layers with their own opaque fill can use the picture's LCD
surface even inside a grey panel. The viewport keeps the page backing.

At 1× and 1.25× clear scrolling contents stayed on the page backing.
At 1.5× and 2× they had grey text. Div uses the existing scale boundary
for composited scrolling. A solid scroller kept LCD at all four scales.

An explicit transform hint loses LCD even on solid white. An ordinary
transform animation does the same while running and recovers LCD when
it ends, including with forwards fill. A fade alone keeps LCD on an
opaque backing. In the viewport-fixed probes the solid box kept LCD
and the shadowed popup stayed grey throughout opening and after it ended.
`crates/div-engine/src/authored_source/raster_effects.rs` tracks active
effects separately from filled CSS values. Phase changes invalidate
paint even if the final sample has the same value.

The recorder groups the decoration and contents of an axis-aligned
transparent panel so the shadow blends with the page once. A backdrop
filter already has its own group. Preserving the surface geometry lets
an independently backed descendant use LCD. The recorder chooses the mask
before building the web font outline and stores the final edging with
each run in the text blob.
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

Use `python3 tools/qualification/capture_popup_text_oracle.py --coverage --components --results-dir out/popup-coverage`
for the [additional 33 cases](../../tests/fidelity/fixtures/popup-text-v1/coverage-linux.json).
At `182d94fd` the rule missed 36 of these 264 lines on Windows. The nine
subjects were narrow, short, under-ink and inset fills, negative spread,
the gradient and the nested opacity, filter and scroll backings. Each
failed at every scale.

At `b3d935cb` the original Linux requests passed 946 tests, including
`native_opacity_lcd_text`. That revision predates the new rule and fixture.

Linux at `4ddc5b87` passed 1,013 tests. The first engine and UI command
below also included `--test native_opacity_lcd_text`. Paint and text ran
their library tests and `paint_program_replay` and `text_paint_tests`.
The renderer built successfully. All 1,080 smoothing decisions agreed.

At `182d94fd` Linux passed 1,177 tests with the four commands below
and `--test native_opacity_lcd_text` added to the first engine and UI
command. The renderer built with `cargo build --locked -p div-components-render`.
The ink pixel and coloured pixel counts matched Chrome on all 24 lines
over white in `fixed-solid`, `fixed-shadow` and `fixed-clear`.

At `e2bf22bd` the same Linux commands passed 1,179 tests and the
renderer built. Both operating systems matched all 1,344 smoothing
decisions. The following checks ran at that revision on Windows.

- `cargo test --locked -p div-paint -p div-text --lib` passed 842 tests,
  with one existing Linux-only glyph test ignored. The expanded
  `-p div-paint --lib layer_text` check passed at 1, 1.25, 1.5, 1.75 and 2×.
  It compares replay and partial raster with full frames in both directions.
- `cargo test --locked -p div-paint -p div-text --test paint_program_replay --test text_paint_tests --test recorded_font_lifetime --test recording_reuse --test backdrop_tiles --test positioned_text_blob_tests --test display_scale_tests --test shaping_tests --test shaping_advanced_tests`
  passed 228 tests.
- `cargo test --locked -p div-engine -p divui --features divui/testing --test popup_text_oracle --test animation_transform_ownership --test opacity_operation_folding --test paint_damage --test partial_raster --test text_raster_oracle --test css_animations --test composed_values_in_motion --test visual_effects_oracle`
  passed 52 tests. All 1,344 smoothing decisions agree, including 60
  finished frames checked against a fresh raster. This checks the kind
  of smoothing, leaving full-picture equality to the component harness.
- `cargo test --locked -p div-engine -p divui --features divui/testing --test targeted_sampling --test animation_effect_stack --test top_layer_paint --test popover_top_layer --test backdrop_motion --test backdrop_stylesheet --test css_animations_oracle --test partial_raster_curves`
  passed 50 tests.
- `python -B -m unittest tools/qualification/test_capture_popup_text_oracle.py tests/fidelity/components/harness/test_state_pictures.py tests/fidelity/components/harness/test_reference_harness.py`
  passed 42 tests, including classification of 12 pinned opacity pictures.

## Component comparisons

Run `python3 tools/qualification/compare_popup_text.py --before BEFORE --after AFTER --popups out/popup-coverage/components`
with the Linux renderers. To reuse the state pictures, pass
`--states` with the earlier comparison directory. The script compares
both renderers against the same Chrome pictures and checks each of the
1,080 Chrome RGBA hashes against the two evidence files. It fails if
any picture has more mismatched pixels.

The baseline renderer at `ac63b571` (SHA-256 prefix `9a616348b5e7`) and
the renderer at `182d94fd` (`fa093f3a39e2`) gave the following results.
This comparison predates the additional coverage cases, the return of
transparent groups and the static page focus change. All Chrome hashes agreed.

| Pictures | Exact before and after | Fewer differences | Unchanged | Worse | Different pixels before | After |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| Open | 0/80 | 72 | 8 | 0 | 1,113,005 | 630,258 |
| Closed | 72/80 | 0 | 80 | 0 | 4,125 | 4,125 |
| Component states | 654/920 | 56 | 864 | 0 | 1,103,292 | 852,999 |

All eight Tooltip pictures are unchanged. Every other open picture
improved. All 56 changed state pictures show Dialog. The earlier renderer
(`52cac56bd62a`) made the light Sheet worse by 23 pixels at 1.25× and
193 at 1.5×. With run masks those two improve by 3,839 and 4,770 pixels
against baseline.

## Static reference state

The [manifest](../../tests/fidelity/components/reference/popup-pages/provenance.json)
identifies run 51830139086. The hashes of both the
[entry point](../../tests/fidelity/components/reference/popups/entry.tsx)
and the [page builder](../../tests/fidelity/components/reference/popups/build-popups.mjs)
match. The builder dumps the opened DOM, removes scripts, sets anchors
and disables transitions and animations. Loading that markup afresh
loses the active element. None of the 40 saved pages contains a script
or an autofocus attribute. The first Select option retains a highlight
attribute but its colour depends on `:focus`.

The static renderer now blurs the active element after opening the
popup, then waits for transitions to finish. Static geometry follows the
same path. The components, traces and `states` keep their original focus
behaviour. In particular, `states.json` explicitly focuses Cancel at rest.

With grouped panels and explicit glyph masks the Windows rerun at
`771ad3b66` passed
the three integration commands above (228, 52 and 50 tests), and
`cargo test --locked -p div-paint --lib FILTER` for `layer_text`,
`will_change` and `opacity` (3, 2 and 13, with overlap).
`cargo test --locked -p div-components-render --test popup_pictures`
passed both tests. All ten panels remained visible. At 800 by 600 in
the light theme, the static Dialog and its focused state pictures differ
only around the buttons. Cancel changes 956 pixels in [417,310,503,352)
and Save changes 1,008 in [505,310,634,352).

Linux at `771ad3b66` built the renderer and passed both picture tests,
the same three paint filters (3, 2 and 13) and the three integration
commands (228, 55 including `native_opacity_lcd_text`, and 50). All
1,344 line classifications match on both systems. The 24 Linux ink
counts also match. The separate binary unit tests in `static_page.rs`
were not run. The Windows queue accepted named integration targets and
filtered library tests and refused the binary test filter.

Two additional checks at the same revision passed on Windows.

- `cargo test --locked -p div-paint -p div-engine -p divui --features divui/testing --test source_layer_program --test source_layer_raster --test bleed_layer_fold_tests --test text_paint_layout --test text_paint_change --test svg_partial_raster` passed 16 tests.
- `cargo test --locked -p divui --features windows --test present_damage`
  passed the test that compares a window updated only in damaged regions
  with a full frame. This target contains no tests without a platform feature.

## Differences to check in the next comparison

- **Paint, compositing.** In the light Context Menu at 1x the transparent
  group at `4ddc5b87` matched the shadow but left 1,009 differences in
  grey lettering, up to 49 levels. At `182d94fd` explicit glyph masks
  brought lettering within two levels, while the shadow differed by one
  level at x=100 and 101. The new recorder keeps both the transparent
  group and the explicit masks. Opaque nested layers retain access to
  LCD geometry. A backdrop filter already has its own group.
- **Paint, overlay and shadow.** At `4ddc5b87` the light Dialog at 1x
  differed by one level in 9,218 of its 13,112 differing pixels. Most
  were in rows 360 to 393. Check the combined group's rounding.
- **Static fixture focus.** Dialog, Alert Dialog and Sheet showed button
  rings. In the light Select at 1x the first option had level 245 where
  the reference had white. Check after clearing focus.
- **Icon painting.** The close icon in Dialog and Sheet differs near
  its strokes. At 1x in Dialog the levels were 174 in Chrome and 168 in
  Div. Check opacity grouping and stroke antialiasing separately.
- **Decoration painting.** Tooltip's 13 to 127 differing pixels are near
  the arrow and rounded corners. In the 34-pixel case 33 differed by
  one level. Tooltip uses LCD in both renderers.
- **Text.** At `4ddc5b87` the light Dropdown Menu at 2x had 144 pixels
  with unequal RGB channels where Chrome had grey. Check the remaining
  differences against the line rectangles after recording explicit masks.

## Open

The comparison report counts differences inside each line and outside
the union of the measured rectangles.

The existing `native_opacity_lcd_text` test also
records differences in grey glyph pixels. The text owner needs to check
that separately from the choice of smoothing. Recheck positioning,
stacking, backgrounds and shadows, transforms, opacity, filters, overflow
and text in the census. No new qualification result yet.

## Sources

Original work. The pinned Linux Chrome 147.0.7727.50 captures, the component
evidence and the opacity fixtures in this repository supply the observations.
