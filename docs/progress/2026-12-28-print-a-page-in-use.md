# Printing a page in use, `clip` for observers, focus from code (28 December 2026)

- **Colours on paper:** a contrast theme forces nothing on paper, and `color-scheme: light dark` is light there. System colours, `(forced-colors)` and `(prefers-color-scheme)` stay as in the window, and the sheet has the theme's `Canvas` (`div-engine`: `forced_style.rs`, `page_boxes.rs`).
- **Anchors on paper:** a box whose anchor is on a later page is printed there, and it follows an anchor that a page break moves (`anchored_boxes.rs`, `print.rs`).
- **Pages:** a page takes whole CSS pixels of the flow. A fixed box that starts after the first page starts on its own page (`div-layout`: `pages.rs`).
- **Top layer:** a popover or dialog with `auto` insets is at the start corner of the viewport, in the window too (`div-layout`: `out_of_flow.rs`).
- **Effects:** paper shows where a transition leads. Effects of an element without a box on paper end; a backdrop does not enter again after printing. `::before` and `::after` have transition and animation events (`css_animations.rs`).
- **`IntersectionObserver`:** `clip` cuts what it reports (`intersection.rs`).
- **Focus:** `focus()`, `blur()` and a window that gains or loses the focus ask for a frame, so the ring is drawn in an idle window.
- **Evidence:** `tests/fidelity/fixtures/print-state-v1`: 250 cases of pinned Chrome 147; 233 of its pages are Div's too, as pictures and as PDF files. `observer-events-v1` has eleven more cases.
- **Verify:** `divui`: `--test print_oracle`, `--test observer_events_oracle`, `--lib app::tests::a_focus_from_code_asks_for_one_redraw`; `python3 tools/qualification/check_print_pdfs.py <directory> --oracle tests/fidelity/fixtures/print-state-v1/chromium-linux.json`.
- **Gaps, each named by a test:** a scroll timeline of the page prints the value the window shows (`div-engine`: `css_timelines.rs`); a fixed box with `auto` insets after a forced break; no events for `overlay` (`div-gaps.json`); a fixed box in an element with `clip` or `clip-path` is not cut (`div-paint`; `clip_property`, `observer_events_oracle`); Chrome's own answer for `scrollMargin` with `clip` and `clip-path` on one scroller (`observer_events_oracle`); animations of `::marker` (`div-engine`; `list_markers`).
