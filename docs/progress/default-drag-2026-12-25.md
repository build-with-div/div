# Default dragging and text drops (2026-12-25)

Evidence: `tools/qualification/capture_default_drag_oracle.py` against pinned Windows Chrome 147 (drags intercepted through DevTools) wrote `tests/fidelity/fixtures/default-drag-v1/chromium-windows.json`; `crates/divui/tests/default_drag_oracle.rs` replays it (2 tests, 11 scenarios, pass).

- Links with `href` and images drag without `draggable`; `draggable="false"` still stops it (divui `drag_drop.rs` `draggable_source`, div-engine `html_serialize.rs` `drags_by_default`). The drag starts after 4px, as before.
- A press on the page's selection arms a drag of it (div-engine `page_selection.rs` `pressing_page_selection`, divui `pointer_dispatch.rs`); a press inside a link selects no text.
- Default data before `dragstart`: a link `text/uri-list`, `text/plain` (its href), `text/html` (its outerHTML); an image `text/uri-list` (src) and `text/html`; a selection `text/html` and `text/plain`. outerHTML comes from a new serializer written from WHATWG "Serializing HTML fragments".
- A text field the user can change accepts dropped `text/plain` without a listener (copy). On drop it takes the focus and the text goes in at the drop point as `insertFromDrop`, selected; `dragend` reports copy. A cancelled `drop` or a read-only field leaves it alone.

Gaps (named in the test): `dragstart`/`dragend`/`selectstart` go to the text's element, where Chrome targets the text node; a selection's `text/html` is its escaped text without Chrome's inline styles; an image drag carries no `Files` entry; Div sends `dragover` every step; relative URLs aren't resolved; drags to other applications aren't wired.
Regression (Windows, `--no-fail-fast`, on next ce1f6ffa): 96 divui test binaries matching pointer|click|mouse|image|link|select|drag|touch|hover|anchor|area|input_events|form_extras|datalist|native_|forms_ all pass.
