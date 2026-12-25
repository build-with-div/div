# Native control sizes on scaled displays (25 December 2026)

With the browser preset, selects, buttons, and date, time and file inputs were too small at every display scale other than 1
(a file input 253 px wide at 1x, 126.5 at 2x; reported in `state/alpha-blockers-result.json` and `elements/input.mdx`).
`Engine::browser_control_size` measured a control's label with the computed style, which stays in CSS pixels, while layout
runs in device pixels above scale 1 (RFC 0011): every label came out 1/scale of its size. It now uses the used style. A
select's 1px space above and below its text is whole device pixels, rounded down, as Chromium gives it. Checkboxes and radios
are drawn on their border box as laid out, not on the rounded one: at 1.25 a stretched box can end between device pixels.

**Oracle.** `tools/qualification/capture_native_control_boxes_oracle.py` records `getBoundingClientRect` of every native
control (20 input types, a button, three selects, textarea, progress, meter, and checkboxes and radios stretched by flex) in
pinned Chromium 147 at 1, 1.25, 1.5, 1.75, 2 and 3, with `capture_device_pixel_boxes_oracle.py`'s launch flags and Ahem
profile, two equal captures per scale, in a network namespace with only loopback. Fixture:
`tests/fidelity/fixtures/native-control-boxes-v1/chromium-linux.json`. Test: `crates/divui/tests/native_control_scales.rs`,
every control at every scale, exact. Known differences there at scale 1 too, so not from the scale, are listed in
`AT_EVERY_SCALE` with their size, and the test fails when one goes away: a time field is 8 px wider than Chromium's and a
datetime-local field 8 px narrower (the space beside their parts, with Ahem's wide space), and Chromium's file input is higher
than its Ahem button (22 against 25 at 1x). On Windows, text fields at 1.75 and above keep gap `windows-control-widths`. On Linux, widths made of
shaped Ahem text (labels, date parts) are not compared: FreeType gives Ahem an advance of 16.00003 px at 16px (16.16 fixed
point), so they round up past Chromium's at every scale, 1 too (gap `linux-ahem-advance`, owner text). Windows compares them.

`element_pages.rs`: `some_controls_shrink_on_a_scaled_display` became `controls_keep_their_size_on_a_scaled_display`; the
note and the row in `elements/input.mdx` are gone, and `docs-el_input_other-light.png` (drawn at 200%) was drawn again.

Subset check, `subset.py fid-controls --base fab3c36b` with the patterns button, select, input, checkbox, radio, form, control,
appearance, textarea, meter and date (138 pages at each scale): 4 now exact (`css_grid/stretch-grid-item-checkbox-input`,
`-radio-input` and their refs at 1.25), 4 better (`css_flexbox/stretch-flex-item-checkbox-input`, `-radio-input` and refs at
1.25: 689 to 544 and 1004 to 549 pixels), none worse. No page of this subset changed from the label fix. Left: the column-flex box of
`stretch-flex-item-*` at 1.25, which Chromium draws as a slightly smaller square starting on the next whole device pixel. Needs census: yes (checkbox and radio paint above scale 1).

Tests: Windows `divui` `native_control_scales`, `native_control_geometry`, `element_pages`, `site_pages`; Linux `divui` (21
control test files), `div-engine` lib and three native-control files, `div-paint` lib: all pass.
