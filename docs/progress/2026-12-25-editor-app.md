# Text editor sample, 25 December 2026

`examples/rust/editor` is a plain text editor: typing, input methods, selection by mouse and keyboard, clipboard, grouped undo, find, open and save,
unsaved-changes question. Only the lines in view have elements.

- New API: `TextNode::range_client_rects` and `Document::caret_position_from_point` (`crates/div-engine/src/text_range.rs`).
- Fixed: a preserved tab counts as one character for page selection and copying (`page_text.rs`).
- Evidence: `tests/fidelity/fixtures/editor-v1`, from `tools/qualification/capture_editor_oracle.py` (pinned Chrome 147, Linux).
- Verify: `cargo test -p editor`; `cargo test -p divui --test editor_oracle` (exact rectangles on Linux only).

Named gaps: `pre-wrap` breaks before a word whose trailing space should hang; tops and heights of ranges keep fractional font metrics; the accessible
text field of the editor is empty; no replace, syntax colours or drag and drop of text. Undo keeps typing after a new line in one step, Chrome splits it.

Clean-up: `text_range.rs` and `page_text.rs` match text with layout separately; the capture's redo key is Ctrl+Z, so an empty redo undoes there.
