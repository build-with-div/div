# Editing menus in text fields, 29 December 2026

Divui now opens an editing menu after an uncancelled `contextmenu` in a text
input, text area or editing host. The existing native popup handles placement
and painting without the optional `menu` feature or a new dependency.
`Document::set_field_menu` replaces labels and adds app actions. AccessKit
receives the menu, its items, their disabled states and the active item.
The field keeps DOM focus. Commands use the existing editing paths.

Div-engine preserves a selection under the pointer and places a caret
elsewhere on Windows and Linux. The macOS word selection rule is unverified.
See the Windows event cases in `tests/fidelity/fixtures/contextmenu-v1` and
the Linux page selection cases in `tests/fidelity/fixtures/text-selection-v1`.
The menu design is Div's own. No browser pixel comparison was run.

## Verification

On Windows, `test --locked -p divui --features testing --test field_menu`
passed 10 tests, including the dark render and AccessKit focus changes.
With `--features testing,menu` it passed 11, including an app menu override.
With the same features, `--lib -- field_menu context_menu scroll_notification_tests pointer_helpers_send_chromium_sequences`
passed all 7 selected tests.

The existing `contextmenu_oracle`, `text_entry_oracle`, `text_control_oracle`,
`text_selection_oracle`, `editing_host_keys_oracle`, `rich_clipboard_oracle`,
`text_control_selection`, `accessibility_screen_reader` and `native_popups_draw`
targets passed with `testing`. The Linux caret raster case and a measurement
were not run. With `testing,menu`, `contextmenu_oracle`, `native_popup_windows`
and `native_popups_draw` passed. The separate `--test popup_windows` failed
at private desktop creation in `crates/divui/tests/popup_windows.rs:375`
before testing any popup. Linux and macOS were not run.

## Sources

Original work.
