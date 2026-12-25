# Form extras: inert, default summary, search clear, number repeat (2026-12-25)

Evidence: `tools/qualification/capture_form_extras_oracle.py` against pinned Windows Chrome 147 wrote `tests/fidelity/fixtures/form-extras-v1/chromium-windows.json`; `crates/divui/tests/form_extras_oracle.rs` replays it (5 pass).

- `inert` (div-engine `inert_attribute.rs`, `dialog.rs` is_inert, `page_text.rs`, `page_selection.rs`, `find_text.rs`): no focus by Tab, script or press; presses go to the body; no selection by drag; `Document::find` (new, like `window.find()`) skips inert text and field values; a focused element that becomes inert blurs.
- `details` without `summary`: UA rule `details:not(:has(> summary))::before` shows "Details" with a disclosure marker; the details is focusable, a press on that line or Enter toggles it and queues `toggle` (`details_summary.rs`, `label_activation.rs`, `forms.rs`).
- Search field clear button: 9px glyph 1px after the text, drawn when focused with a value (div-layout/div-paint `spin_button.rs`); a press on it clears with `input` + `search`; Escape clears, Enter fires `search` (divui `search_field.rs`).
- Number arrow held: steps again 250ms after the press, then every 50ms, on the frame clock (`control_keys.rs` `repeat_spin`); `change` on release.

Gaps: Chrome's double click on inert text still selects the next word (a Chrome quirk, not copied); Tab past the last element goes to Chrome's toolbar, Div has none; Space on a summaryless details isn't captured; find has no match highlight UI.
Regression (Windows, `div.py cargo root test -p divui --features "async http testing windows"`): dialog_*, focus_*, forms_activation*, link_focus, native_controls_oracle, native_focus, native_popups_draw, native_popup_windows, text_selection_oracle, input_events_app all pass.
