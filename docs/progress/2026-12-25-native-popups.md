# Native popups and controls, 25 December 2026

- Under `StylePreset::BROWSER` a `select` opens its list, and date, month, week, time, datetime-local and colour fields open a picker, with the pointer, the keyboard and `Element::show_picker()`. Popups are drawn over the page inside the window (`Document::has_open_popup`).
- List boxes choose with clicks, drags, Ctrl, Shift and keys; number fields draw and take their spin button; ranges take arrow and page keys; file fields open the system's dialog (feature `dialog`) or `Document::set_file_chooser`, and have `files()` and `set_files()`.
- New DOM calls: `step_up`, `step_down`, `value_as_number`, `set_value_as_number`, `selected_indices`, `set_selected_indices`, `is_picker_open`. Feature `menu`: `Document::show_menu` and `Element::set_context_menu` draw a `Menu` at a point.
- `backdrop-filter` also draws on `::backdrop`. Chosen files are in `FormData` (`FormData::files`), by name where only text goes.
- Evidence: `tests/fidelity/fixtures/native-popups-v1` (Chromium 147.0.7727.50, Linux, headless, offline), by `tools/qualification/capture_native_popups_oracle.py`. Tests: `native_controls_oracle`, `native_popups_draw`.
- Known differences are listed in `GAPS` in both tests. Div's own design: the look of the popups, the colour picker's steps and Tab order, popups that stay inside the window. Measured at 1x on Linux only.
- Not built: `appearance: base-select`, `datalist` suggestions, the clear button of a search field and native context menus on Windows.

## Sources

Original work. HTML (form control infrastructure, `showPicker()`, step base), Chromium 147 black-box captures, RFC 9636 (time zone files).
