# Accessibility: contrast themes, reading a page's text, messages (26 December 2026)

- **Contrast themes.** `forced-colors`, `prefers-contrast` and `prefers-reduced-transparency` are evaluated, and `forced-color-adjust` works
  (`div-style/src/forced_colors.rs`, `div-engine/src/forced_style.rs`). Built-in controls, their lists and pickers, scroll bars, focus rings, selections and the
  ground behind text follow the theme. Windows reads the theme; Linux reads the portal's `contrast`. `Document::set_forced_colors` is for tests and previews.
- **Reading.** Each line of page text and of a field is a run with words and character places, right-to-left lines too (`static_text_runs.rs`).
  AccessKit panics when a line leads to a run that is not in the tree or not in the text that is read: a screen reader that asked for the line of
  "One" in `One <b>two</b>` would have ended the app. So a line of a text ends with that text, and hidden, inert and moved text is in no line.
- **When it is told.** A change for a screen reader alone, such as `aria_notify` at the end of a background task, no longer waits for the next frame.
  A screen reader that is turned off and on again on Linux gets the whole tree; before, it got the difference to the last one, on which AccessKit panics.
- **Messages, braille, canvas.** `Document::aria_notify`, `aria-braillelabel`, `aria-brailleroledescription`, and the place of a focus ring drawn on a canvas.
- **Evidence.** `tests/fidelity/fixtures/forced-colors-v1`: computed colours, pictures and texts of the pinned Chrome 147 with its emulated light and
  dark palettes and without. Capture: `tools/qualification/capture_forced_colors_oracle.py`. Tests: `forced_colors_oracle`, `reading_text` (divui).
- **Gaps.** Not compared with Chrome under a real Windows contrast theme, nor tried with a real screen reader. The emulated palettes give `CanvasText`
  and `ButtonText` one colour, so an edge drawn in the wrong one of the two would pass. The emulation leaves `prefers-contrast` alone: its value under
  a theme follows Media Queries 5. In an element with `role="document"`, which is read as one text, a line also ends where a `<b>` or a link begins. Vertical text and pieces of mixed direction have words but no character places. `inverted-colors` and the whole
  page as one text are missing. The Linux bridge has no place for braille attributes and several states. A text that a screen reader asks to see
  is scrolled into view whole, not the line it reads. A button inside a sentence divides it into three paragraphs, and an empty line made with `<br>`
  is not read. The words of `aria_notify` stay in the tree until the next message. Options of a drop-down that are disabled are gray; Chrome leaves
  their computed color alone. The menu bar that Div draws on Linux marks its open menu with a ground only, which a theme takes away.
- **Edited fields.** The part of a date that is edited and the arrows of a number field, with a line around them, have the theme's colours, as recorded.
  So have the cross of a search field and the triangle of a field with a list, which were dark on a dark ground. Chromium on Linux keeps the blue of
  its cross. A bar whose own look the page took has the ground's colour, a meter's value `Highlight`; an element that keeps its colours keeps its ring.
- **An empty field** in an element with `role="document"` made AccessKit walk that text for ever; its run is a line break of no width there.
- **Pictures.** Six round or see-through controls (`ROUND` in the test) are compared with a play of one color level and eight pixels. All other pictures
  are compared exactly. Each is alone on its page: Chrome's raster of a round edge changes by a level with its place on a longer page.
- **Two known differences**, which the test holds with Div's own pixels. The scroll bars of a text area (`overflow: scroll`) cover its resize grip, in
  the page's own colors too, and the line Chrome draws around that corner is missing (`paint_element_scrollbars` in `div-paint/src/painter.rs` paints
  after `paint_textarea_resize_grip`). The plain ground of a text beside a float is 1/64 of a pixel narrower than in Chrome. It has the
  width of the text's fragment; the text's client rectangles are as wide beside a float as without one.
