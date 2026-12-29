# What the motion and interaction samples needed — 25 December 2026

- Mouse and pointer moves carry `movement` (`movementX`, `movementY`): the way since the pointer's last input, 0 on every other event.
- `Element::focus_with(FocusOptions { prevent_scroll, focus_visible })`, the options of the web's `focus()`. A key press makes the focused element match `:focus-visible`, also after a mouse press.
- `Element::is_modal()`, as `matches(":modal")`; `TestApp::with_options` for a test with Chromium's LCD text.
- Text drawn with LCD antialiasing no longer goes to the row above inside flex containers, list items, flow roots and decorated inline boxes: its baseline goes to the nearest device row there too.
- In flex and grid containers the next item covers an outline that reaches it, as items paint one after the other as units. In block containers the outline stays on top, as before.
- Evidence, captured from Chrome for Testing 147.0.7727.50 on Linux: `pointer-movement-v1`, `focus-options-v1` (58 scenarios), `fractional-baseline-v1` (13 kinds of box, 7 offsets, 4 scales) and `item-outline-v1` (15 cases); recaptures of the last two are equal.
- Verify: `cargo test -p divui --test pointer_movement --test focus_options --test item_outline`, and on Linux `--test fractional_baseline`.
- **Needs census:** the baseline change moves LCD text at fractional heights, and `:focus-visible` after a key press can show an outline, and outlines of flex and grid items can lose the part under the next item.
- At 1x 12 of the 13 kinds of box are exact now. Named in the test with their pixel counts: an inline box with fractional vertical padding (Chromium rounds the box, then adds the padding), 14px text at 1.25x and 1.5x, and the glyphs of 13px text at 2x. The last two are the same at whole offsets.
- At this checkpoint `Element::focus()` left scroll positions alone. The [29 December repair](2026-12-29-form-focus.md) added scrolling on focus.
- Gaps: the screen point equals the client point; movement after the pointer leaves the window was not captured. The Windows LCD profile takes the same baseline path and has no capture of its own.

## Sources

Original work. HTML (`focus()` and its options), Selectors 4 (`:focus-visible`), Flexbox 1 section 4.3 and Grid 2 section 4 (items paint as units), Pointer Lock and Pointer Events 3 (`movementX`), and the captures above.
