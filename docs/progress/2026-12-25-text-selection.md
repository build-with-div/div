# Page text selection, 25 December 2026

Page text can be selected with the mouse and the keyboard, copied and styled.

- Engine: `page_layout.rs`, `page_text.rs`, `page_selection.rs`, `selected_paint.rs`. API: `Document::selection()` (`crates/divui/src/selection.rs`).
- Evidence: `tests/fidelity/fixtures/text-selection-v1`, captured twice from pinned Chrome 147 by `tools/qualification/capture_text_selection_oracle.py`.
- Verify: `cargo test -p divui --test text_selection_oracle` (127 scenarios, 3 autoscrolls, 8 `::selection` styles).
- `user-select: contain` is refused: Chrome 147 refuses it too (`supports` in the capture).

Named gaps: no drag and drop of selected page text; `selectstart` goes to the text's element, not its text node; Shift+PageUp/PageDown
are not handled for a selection; `::selection` does not style text controls; the highlight stays blue in an inactive window; a selection whose node
is removed is cleared, not moved to the parent. Offsets are UTF-8 bytes. The paint test does not compare the antialiased columns between two letters.

Clean-up: the page's text is rebuilt on every pointer move and on every visual update while text is selected.
