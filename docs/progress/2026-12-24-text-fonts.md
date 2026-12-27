# Web fonts, text fields and text runs

- `stylesheet!` takes `@font-face`: files are embedded at build time, faces follow layers and media, `unicode-range`, weight ranges and metric overrides. Check: `cargo test -p divui --test font_face_rule --features testing`; fixture `font-face-rule-v1`.
- Text fields and text areas: typing, selection by keyboard and mouse, clipboard, undo, drag and drop, composition, scrolling to the caret, a blinking caret. Checks: `--test text_control_oracle`, `--test text_entry_oracle`.
- Right-to-left text that falls back to another font paints as in Chromium: all six canvases of `multi-run-width-v1` have no differing pixel. The Arabic widths with letter spacing match too. Check: `cargo test -p div-canvas --test multi_run_width`.
- Letter and word spacing follow 224 captured probes and four ligatures (`text-spacing-v1`). Check: `cargo test -p divui --test text_spacing_oracle --features testing`.
- Left in `div-layout`: a tab becomes whole spaces before shaping, so it can miss its stop. The test pins it.
- Left in `div-canvas`: digits next to an Arabic word are not measured with letter spacing. The ink box of two spaces in Ahem was not looked at again.
- Not tried in a real window: caret blinking and the place of the composition window. They are tested headless only.
