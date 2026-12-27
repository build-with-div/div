# Area tests: review findings, 25 December 2026

- A setter edits the block of the `style` attribute too, as Chromium's one inline block: a new value replaces the
  attribute's, `!important` or not, and a removal removes it. `runtime_style.rs` replays all 9 captured scenarios (34 records).
- Backdrop pixels are Chromium's exact ones: `backdrop-pixels-v1`, two equal runs of the pinned Chrome.
- `on:click:passive` has a test that fails if `view!` drops the option.
- Gap rows of `support/real_zoom.rs` hold Div's value again and must be used. M16 is pinned on Windows as on Linux.
- CI runs `tools/ci/check_debug_assert_side_effects.py` and its tests. Tests at two scales say so in their names.
- Gap `style-attribute-after-setters`: assigning the `style` attribute drops what setters wrote in Chromium; Div keeps it.
- Gap `style-attribute-text`: `get_attribute("style")` gives the assigned text; Chromium gives the block after a setter.
- Gap `windows-atomic-word-y`: at 3x the word was at Chromium's 487 before device-pixel layout, and is at 487.33 now.
- Gap `windows-antialiased-text-width`: no Chromium width is recorded on Windows; the test pins Div's four values as such.
- Clean-up: 30 files of `div-engine` define their own `WHOLE_SCALES` or `UNSCALED`.
