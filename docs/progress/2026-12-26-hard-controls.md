# Sliders, summaries and five more faults of the features page

26 December 2026.

- **`<input type="range">`.** The middle of the thumb follows the pointer, so the thumb's 16 pixels are no part of the way. Only the main button moves it, a
  press on the thumb changes nothing until the pointer moves, a cancelled `mousedown` doesn't take hold of it, and `change` comes only when the value at the
  release isn't the one at the press. Right to left, the lowest value is on the right, for the pointer and in the picture. A value above the last step goes
  to that step. The C interface does the same, but its events name no button, so any
  press counts as the main one there.
- **`<summary>`.** Enter, Space and a click on an element inside it open and close the `<details>`. A link, a form control or a label with a control inside
  it keeps its click. A second `<summary>` opens nothing.
- **The value of a slider** follows its limits: the authored value or the middle, whatever the order of the attributes, and a value the user set is
  brought within changed limits. Before, `type`, `min=0` and `max=10` in this order gave 50.
- **`text-overflow: ellipsis`** also draws with `overflow: auto` and `scroll`. The box still scrolls over the whole line, also with `hidden`, whose
  `scroll_width` left the cut text out.
- **`background-attachment: fixed`** stays in the viewport while the page or a box scrolls. Such a page repaints when it scrolls.
- **`color-scheme: dark`** without the browser look gives the root element white text: `color` starts as `CanvasText`, also for `color: initial`.
- **`@supports font-format()`** knows `woff` and `woff2`.

Evidence: `native-popups-v1` (`range_click`, `range_drag`), `touch-and-caret-v1` (`range_horizontal`, three steps that were listed as gaps),
`text-limits-v1` (`dots-overflow-x`, and the scroll sizes of twelve `dots-` cases), `padded-line-scroll-v1` (`ellipsis`, that was listed as a gap), and for the rest the HTML Standard (rendering of range controls, the summary element), the DOM Standard (dispatch), CSS
Backgrounds 3 section 2.5, CSS Color 4 section 3.2 and CSS Fonts 4 section 4.3.1.

Verify: `cargo test -p divui --features async,testing --test sliders_and_summaries --test fixed_background_scroll --test text_limits --test
native_controls_oracle --test touch_and_caret_oracle --test padded_line_scroll --test element_pages` and `cargo test -p div-engine -p div-paint -p div-style --lib`.

Named gaps:

- No recording has a press on the thumb away from its middle. That it changes nothing is how Chrome is known to act, not a measured value.
- No recording has the picture of a right-to-left slider; its filled part is the left-to-right one mirrored.
- A touch on the track sets the value at once, where Chrome may wait for the finger to move or lift.
- Chromium clamps a slider's value after each `setAttribute`; Div takes what the attributes give together, as in markup (`range_coarse`).
- In a padded box with vertical writing the end padding after a cut line isn't scrolled over.
- Vertical sliders and tick marks, `<details name>`, a `toggle` for `set_open`, and `font-tech()` are still missing.
- An ellipsis in a single-line text field with `overflow: auto` is still missing.
