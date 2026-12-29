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
the renderer at `2cdf2a113` (`b29e300c61c9`) gave the following results.
This includes the static page focus change below. All Chrome hashes agreed.

| Pictures | Exact before | Exact after | Fewer differences | Unchanged | Worse | Different pixels before | After |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| Open | 0/80 | 25/80 | 76 | 4 | 0 | 1,113,005 | 20,328 |
| Closed | 72/80 | 72/80 | 0 | 80 | 0 | 4,125 | 4,125 |
| Component states | 654/920 | 660/920 | 56 | 864 | 0 | 1,103,292 | 36,569 |

Only Tooltip at 1× and 2× is unchanged. Every other open picture
improved. The 25 exact open pictures include all eight Alert Dialogs,
five Hover Cards, five Popovers, four Dropdown Menus and three Menubars.
All 56 changed state pictures show Dialog. The six new exact pictures
show its close button hovered at 1× and 2× or keyboard-focused at 2×,
each in both themes.

The renderer at `9ed32c18f` (`b07b44dcc7bc`) had 13 open pictures exact
and 245,998 differing pixels. The 920 states had 654 exact and 592,327
differing pixels. At `771ad3b66`
(`70fb4c5a6ad9`) 72 open pictures improved, with 255,933 differing pixels
in the open pictures and 631,897 in the state pictures. At `182d94fd`
(`fa093f3a39e2`), with just the glyph masks and the earlier focus state,
open pictures differed at 630,258 pixels and state pictures at 852,999.
The earlier renderer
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

Two additional checks passed on Windows at `771ad3b66` and Linux at
`eebb7ddee` with the same code.

- `cargo test --locked -p div-paint -p div-engine -p divui --features divui/testing --test source_layer_program --test source_layer_raster --test bleed_layer_fold_tests --test text_paint_layout --test text_paint_change --test svg_partial_raster` passed 16 tests.
- `cargo test --locked -p divui --features windows --test present_damage`
  (with `--features linux` on Linux)
  passed the test that compares a window updated only in damaged regions
  with a full frame. This target contains no tests without a platform feature.

## Remaining differences at `771ad3b66`

Of the 255,933 differing pixels in the open pictures, 232,321 differ by
one level, 2,529 by 2 to 4, 4,648 by 5 to 20 and 16,435 by more than 20.
The locations below come from the Linux difference boxes and the text
ranges measured in the matching Chrome frames.

- **Paint, compositing.** In the light Context Menu at 1x the transparent
  group at `4ddc5b87` matched the shadow but left 1,009 differences in
  grey lettering, up to 49 levels. At `182d94fd` explicit glyph masks
  brought lettering within two levels, while the shadow differed by one
  level at x=100 and 101. With both changes only 100 pixels differ by
  one level in [104,108,166,172), which includes the disabled Forward row.
- **Overlay and shadow.** In light Dialog at 1×, 8,912 of 8,930 pixels
  differ by one level. Sheet has 61,750 one-level differences over the
  eight pictures. The reference uses a separate half-black fixed element.
  Div uses a dialog backdrop. The order of blending needs measurement.
- **Static fixture focus.** The bright button rings and first-option
  highlight are gone. At 1× light Select has 79 differences, all by one
  level in [18,164,73,187), below the first two options.
- **Text position.** At 1.25× a temporary recording trace in Windows
  Dialog showed untransformed device baselines of 500, 532.5 and 587.5
  with a translation of −92.25. The Linux differences above 20 occupy
  [512,427,1068,499), covering the description and footer. Alert Dialog
  shows the same pattern. Snapping before translation leaves the title
  alone and moves those two baselines down one row.
- **Select layout.** At 1.25× Chrome's Apple range starts at device
  y=119.484375. Div's baseline is 137.5, a half-row tie. Chrome's first
  line after the heading starts 1/64 pixel above the expected 119.5.
  This also affects Banana and Grapes. Measure heading height and item
  position independently before changing line layout.
- **Menubar anchor.** The static manifest fixes the wrapper at (17,56)
  CSS pixels. The trigger follows a 1px border and 4px padding. Div's
  −4px alignment offset cancels that padding, leaving a snapped border.
  At 1.25× the wrapper starts at device x=21 instead of 21.25 and at 1.5×
  at 25 instead of 25.5. New Tab starts at 37 and 44 in Div and at 37.25
  and 44.5 in Chrome. The fixture requires Div to position its own menu.
- **Shortcut text.** The isolated differences at the right of the first
  menu rows coincide with the command symbol in ⌘[, ⇧⌘P and ⌘T. There is
  no submenu chevron in those fixtures. At 1.25× all 113 light Dropdown
  Menu differences are in [138,129,150,141) within the shortcut range
  [122,126,164,145). A Windows trace shows a separate fallback run between
  two Geist runs there. Check the Linux face and its grayscale strike.
- **Icon painting.** The Dialog and Sheet close icon uses the same two
  stroked paths and 70% opacity on both sides. Sheet's largest difference
  at 1.5× is 13. Stroke coverage and group opacity remain to be separated.
- **Panel edges.** At 2× the 35 light Hover Card and 35 light Popover
  differences are in rows 252 to 262. Their last text ranges end at 232.
  The lower rounded edge differs by at most five levels.
- **Tooltip decoration.** The 1.25× and 1.5× differences above 20 are
  confined to the arrow. The saved page positions the square on the
  edge, then translates and turns it. Div previously added the offset
  to layout before snapping the background. The change keeps that
  offset in the transform. The unstyled primitive keeps its placement.

## Fractional placement checks

In a temporary Windows run of the headless renderer at all four profiles
on light Dialog, Alert Dialog, Select, Menubar, Dropdown Menu, Sheet and
Tooltip, the changes affected four of 28 pictures. Only the 1.25× Dialog
and Alert Dialog description and footer moved. Tooltip changed at 1.25×
and 1.5×. Its 31 and 29 changes above 20 levels occupy [88,64,102,71)
and [106,79,123,86), the same counts and boxes as the Linux differences.
This local check does not establish exactness against Chrome.

The Windows checks for this change passed 181 tests.

- `cargo test --locked -p divui --features testing --test popup_text_oracle`
  passed all three tests, including the two opposite translation directions.
- `cargo test --locked -p div-components --lib tooltip` passed 15,
  `cargo test --locked -p div-paint --lib layer_text` passed four and
  `cargo test --locked -p div-components-render --test popup_pictures`
  passed two.
- `cargo test --locked -p div-paint -p div-text --test text_paint_tests --test paint_program_replay --test recording_reuse --test transform_tests --test transform_ownership --test positioned_text_blob_tests --test display_scale_tests` passed 114.
- `cargo test --locked -p div-engine -p divui --features divui/testing --test text_raster_oracle --test animation_transform_ownership --test paint_damage --test partial_raster --test text_paint_change --test partial_raster_curves --test visual_effects_oracle` passed 43.

Run `python3 tools/qualification/capture_panel_pixels.py --components`
with pinned Chrome on Linux. The 52 small pages vary translations,
line height, fallback and opacity, and compare a shadow on solid grey
with the same shadow over a darkened page. The script records ink
bounds, ink hashes, font identities and shadow samples in
`out/panel-pixels/panels.json` and saves the PNGs. It also records
geometry for all 40 light open pictures in `boxes.json` after verifying
their original hashes.

## Results of the fractional placement checks

At `9ed32c18f` the Linux renderer built and the same commands passed
184 tests, including `--test native_opacity_lcd_text` in the first
command. The panel capture ran on Linux for all 52 cases at four scales
and verified the 40 original light pictures. The component comparison
used the measured text rectangles. No pixel inside one differed for
Dialog, Alert Dialog or Sheet. Open pictures with a difference above
20 levels fell from 28 to 20. Of 245,998 differing pixels, 232,070
differed by one level, 2,167 by 2 to 4, 3,014 by 5 to 20 and 8,747
by more than 20.

- **Select.** At 1.25× the heading in `leading-13` has a used height
  of 34.984375 device pixels including padding, compared with 35 in
  `leading-4`. At the other scales both yield 28, 42 and 56. The
  heading in the original Select page starts at y=76 and the next
  item at 110.984375. Rounding the calculated factor through a
  single-precision percentage and resolving the used height in the
  same order as the `lh` unit reproduces all eight measurements.
  Moving the previous image's text up one row matched Apple and Banana
  exactly. The disabled Grapes still had one-level differences.
- **Menubar.** In `boxes.json` Chrome places the first trigger at
  x=26 and 31 device pixels at 1.25× and 1.5×, matching Div. With
  start alignment and a −4 CSS pixel offset, the positions are 21
  and 25. The [saved anchors](../../tests/fidelity/components/reference/popup-pages/pages/manifest.json)
  place it at 17 CSS pixels at every scale, giving 21.25 and 25.5.
  The static builder overwrites placement. We measured the trigger and
  the saved wrapper, not a live library run. Div still follows its trigger.
- **Menu shortcuts.** The Chrome font report for `A⌘B` and the shortcut
  spans identifies DejaVu Sans for one glyph and Geist for the rest.
  The middle glyph is grey on both sides. The new
  [mask fixture](../../tests/fidelity/fixtures/popup-text-v1/fallback-linux.txt)
  contains the four scales, offsets from the line start, widths, heights
  and inverted grey bytes from `mixed-1`. The capture writes it next to
  `panels.json`. The Linux test checks light hinting on the fallback
  strike independently of advance measurement.
- **Overlay.** At 1× the first three shadow samples over opaque #7f7f7f
  were 111, 113, 116. Chrome gave the same values over blurred half-black
  on white. Without blur they were 112, 114, 117. In Div, putting two
  separate groups inside one group gave 112, 114, 116. Painting the
  unfiltered backdrop and the stationary panel into one transparent
  group gave all 352 samples at the four scales, with a separate
  backdrop when filtered. Descendants that read the backdrop or blend
  with it prevent sharing. The test switches blur on and off and checks
  the resulting frames against a fresh render.
- **Close icon.** In light Sheet at 1× all 16 differences above one
  level lie in [771,19,781,29). On the rising stroke 12 samples are
  174 in Chrome and 168 in Div. The falling stroke and the dark centre
  agree. Stroke edge coverage remains to be checked. In light Popover
  and Hover Card at 2× the differences above one level lie at the lower
  rounded corners. These are outside the letters.

## Focused page comparison

The Linux check at `eebb7ddee` covered `css_position`, `css_overflow`,
`css_backgrounds`, `html_dialog`, `css_display` and `css2_floats` at
four scales. Before and after, 7,076 of 7,524 pictures were exact.
Two pictures of `css_position/resources_position-sticky-fixed-ancestor-iframe-child`
got worse, from 5 to 15 differing pixels at 1.25× and 11 to 19 at 1.5×.
The changed pixels lie on the rounded frame of the fixed native button.
The theme paints the opaque face under the label. Isolating its clipped
frame rounded corner coverage twice. The native frame now supplies its
own backing. The paint test checks the Chrome samples at (26,25) and
(31,30), respectively 162 and 221. The same clip with native appearance
disabled still separates an authored background.

## Windows checks after the panel capture

The following commands passed 348 Rust tests. The fallback test checks
grey coverage on Windows. Its exact DejaVu Sans mask comparison needs
Linux. Regenerating the fixture from the four original `mixed-1` PNGs
reproduced the checked-in bytes. The 42 Python harness tests listed
above passed again.

- `cargo test --locked -p divui -p div-engine --features divui/testing --test panel_raster --test native_line_height --test number_line_height --test font_relative_units --test popup_text_oracle --test text_raster_oracle --test top_layer_paint --test popover_top_layer --test backdrop_stylesheet --test backdrop_motion --test visual_effects_oracle --test partial_raster --test partial_raster_curves --test paint_damage --test animation_transform_ownership --test opacity_operation_folding --test source_layer_raster --test text_paint_change --test text_paint_layout` passed 82.
- `cargo test --locked -p div-paint -p div-text --test panel_glyph --test text_paint_tests --test paint_program_replay --test recording_reuse --test backdrop_tiles --test positioned_text_blob_tests --test display_scale_tests --test shaping_tests --test shaping_advanced_tests --test source_layer_program` passed 230.
- `cargo test --locked -p div-style --lib line_height` passed 13 and
  `cargo test --locked -p div-layout --lib line_height` passed nine.
- `cargo test --locked -p div-paint --lib layer_text` passed five,
  `cargo test --locked -p div-text --lib layer_font` passed one and
  `cargo test --locked -p div-text --lib relative` passed six.
- `cargo test --locked -p div-components-render --test popup_pictures` passed two.

## Linux results after the panel capture

At `2cdf2a113`, the renderer built and 349 Linux tests passed. These
were the Windows commands above with `--test native_opacity_lcd_text`
added to the first, `--test panel_glyph` run separately and
`popup_pictures` not run in that round. The fallback mask and position
matched at all four scales. The fixed native button regression was
gone in the page comparison.

Of the remaining 20,328 open-picture differences, 10,533 were one level,
1,707 were 2 to 4 levels and 1,920 were 5 to 20 levels. All 6,168 above
20 were in the two themes of Menubar at 1.25× and 1.5×, where the saved
and trigger-derived positions differ. The original anchors are unchanged.

- **Text and opacity.** In Select and Context Menu the only affected
  text ranges are the disabled Grapes and Forward. At 1.25× the light
  Select changed from 1,193 differing pixels to 162, including 157 in
  Grapes. Apple and Banana now match. No shortcut range outside the
  shifted Menubar pictures differs.
- **SVG.** The 112 remaining pixels in Dialog and 258 in Sheet lie on
  the close icon, with maximum differences of 7 and 13 respectively.
  The backdrop and broad shadow differences are gone.
- **Other edges.** Hover Card and Popover each have 66 differing pixels,
  all outside text, and Dropdown Menu has 49. Context Menu has 3,531
  outside text, including 3,475 in the dark theme. Tooltip has 270
  outside text and 31 inside the light text rectangles. Its largest
  difference is 11. The rectangle counts alone cannot distinguish the
  glyphs from other ink underneath.

## Stationary borders on scrollers

The Linux comparison at `2cdf2a113` covered 28,216 pictures across
flexbox, grid, multicol, break, box, sizing, display, position, overflow,
backgrounds, floats and dialog. Of these 26,855 stayed exact. Eight
previously exact pictures lost exactness at `mobile-375x667@2`. All
1,372 changed pixels were on purple dotted borders. Every channel
change was one level.

| css_flexbox case | Changed pixels | Same change in reference |
| --- | ---: | ---: |
| flexbox-min-height-auto-003 | 130 | 130 |
| flexbox-min-height-auto-004 | 220 | 220 |
| flexbox-min-width-auto-003 | 134 | 134 |
| flexbox-min-width-auto-004 | 202 | 202 |

The [builders](../../tests/fidelity/pixel-compare/src/wpt/wpt_css_flexbox.rs)
give four neighbouring items visible, hidden, scroll and auto overflow.
In 003 the last two items have a scroll range on the specified axis.
In 004 the perpendicular axis overflows and computes to auto even on
the hidden item. In the flex pages these are n8 and n11, plus n5 in
004. In their references they are n5 and n7, plus n3 in 004.

Div opened a transparent group around each whole item because its
scrolling contents could use a separate backing at 2×. The border
stays put while the contents move. In Chrome the hidden and auto
items in 003 have identical border pixels. Their positions in 004
also give those same pixels. Painting the frame on transparency first
rounded the antialiasing twice. At (224,40) the first purple dot was
RGB (185,115,185) in Div and (185,114,185) in Chrome.

`layer_text/scrolling.rs` now chooses the text mask for scroll contents
without grouping the stationary decoration. The overflow painter still
owns the scroll clip and any backing needed for the scroll offset.
Fixed and top-layer boxes, motion and explicit layer hints retain their
own decisions even if they also scroll.

The [regression test](../../crates/divui/tests/scroll_border_pixels.rs)
uses the eight layouts at the original scale. It checks the first two
RGB samples and the SHA-256 of every four-pixel border in row order.
The boxes are 88×60 at (132,40), (224,40) and (316,40) for the height
cases. Transpose the sizes and origins for width. At 224 the border
crosses a raster tile boundary, so its expected bytes differ. The
Windows test failed at (224,40) before the change and all 24 borders
matched afterwards.

## Checks after the scroll correction

At `bbf779465`, 225 tests passed on Windows and 228 on Linux. Both
systems matched all 24 dotted borders and all 1,344 text smoothing
decisions. The Linux renderer built with
`cargo build --locked -p div-components-render`. The first command
below passed 81 tests on Windows and 84 on Linux with
`--test native_opacity_lcd_text` added. The other counts were the
same on both systems.

The component picture counts above are measurements of `2cdf2a113`.
After the scroll correction the repeat of the 28,216 page comparisons
in twelve areas returned to the counts from before this work.

- `cargo test --locked -p div-engine -p divui --features divui/testing --test scroll_border_pixels --test popup_text_oracle --test panel_raster --test scroll_over_svg --test svg_partial_raster --test inline_svg_text --test table_background_overflow_phases --test table_cell_contents --test native_control_scales --test native_fieldset_scroll_owner --test form_controls_under_change --test transform_scroll_overflow --test animation_transform_ownership --test native_transform_composition --test fixed_in_scrolled_page --test partial_raster --test paint_damage --test text_raster_oracle` passed 81.
- `cargo test --locked -p div-paint -p div-text --test sp11_round22_border_tests --test sp11_round23_border_tests --test sp11_round24_border_tests --test paint_program_replay --test recording_reuse --test text_paint_tests --test panel_glyph --test backdrop_tiles --test transform_ownership --test positioned_text_blob_tests` passed 109.
- `cargo test --locked -p div-paint --lib layer_text` passed five and
  `cargo test --locked -p div-paint --lib scroll` passed 28.
- `cargo test --locked -p div-components-render --test popup_pictures` passed two.

Other content can move inside a scroll clip. The checks cover SVG
text and retained SVG frames, overflow clipping of table backgrounds,
table cells, native form control sizes and damage, fieldset scrolling,
and transforms that change scroll ranges or capture fixed descendants.
These focused checks leave full-page comparisons in those areas open.

## Numeric line heights after integration

The Windows component tests found 106 differences in 8,564 values.
At 12px the comparison reported `15.999999px` for `calc(1 / .75)`.
The component recording says `16px`. The Select capture also requires
the same factor at 15 device pixels to give a line of 19.984375px.

`LineHeight::number_to_px` multiplies font size by the single-precision
percentage before dividing by 100. The style comparisons use that
result directly. Line boxes and font units retain their existing
rounding of the font size and truncate the numeric result to 1/64px.
Inheritance keeps the factor. `lh` uses the local font size and `rlh`
uses the root's. Controls already use the shared text metrics. Initial
letters take a resolved line height and SVG text has no separate
numeric conversion.

Both spellings of the font shorthand and the longhand now parse
numeric literals in double precision through the same percentage
conversion as calculations. The Windows comparison reported exactly
two closed gaps and no new differences. At 14px and 15.75px,
`1.4285714` gives 20px and 22.5px for both the line and `1lh`.
`calc(1 / 3)` at 13.5px still gives 4.484375px. The four remaining
differences in 328 cases are the existing `calc(1 / 0)` layout limit
for `1lh` (33554432px in Div, 33554428px in Chrome).

The commands below passed 82 tests on Windows and 84 on Linux for
the change in `75841db84`. The Linux renderer also built with
`cargo build --locked -p div-components-render`. Both systems passed
the two component-state comparisons, the root line-height check and
both popup picture tests. The Linux version of `calc_oracle` checked
all 328 declarations and the 280 explicit heights. The 48 rejected
declarations use Windows Arial's normal spacing in the capture.

- `cargo test --locked -p div-style --lib line_height`
- `cargo test --locked -p div-components --test component_states`
- `cargo test --locked -p divui --features testing --test calc_oracle --test numeric_line_height --test number_line_height --test native_line_height --test native_font_units --test font_relative_units --test custom_properties_oracle --test shorthands_oracle --test ua_defaults_oracle --test ua_form_controls_oracle --test ua_text_sections_oracle --test popup_text_oracle --test panel_raster --test text_raster_oracle --test inline_svg_text --test native_control_scales`
- `cargo test --locked -p div-text --lib relative`
- `cargo test --locked -p div-text --test panel_glyph`
- `cargo test --locked -p div-layout --lib initial_letter`
- `cargo test --locked -p div-layout --lib line_height`
- `cargo test --locked -p div-engine --test frame_state rlh`
- `cargo test --locked -p div-components-render --test popup_pictures`

## Open

The existing `native_opacity_lcd_text` test also
records differences in grey glyph pixels. The text owner needs to check
that separately from the choice of smoothing. Recheck positioning,
stacking, backgrounds and shadows, transforms, opacity, filters, overflow,
inline layout, font-relative lengths and text in the census. No new
qualification result yet.

## Sources

Original work. The pinned Linux Chrome 147.0.7727.50 captures, the component
evidence, the opacity fixtures and the eight Chrome flexbox pictures
identified above supply the observations. The numeric line heights
also use the pinned Chrome 147 recordings in `calc-v1`,
`line-height-math-v1` and `number-line-height-v1`.
