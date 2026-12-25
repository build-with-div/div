# Keyboard context menu and clicked selects (engine track, 25 December 2026)

Branch `engine/keyboard-contextmenu`, from `next` b4722f61.

## Keyboard context menu

- **Which keys:** Shift+F10 sends `contextmenu` after its `keydown`, and the menu key (`Key::ContextMenu`, key code 93) after its `keyup`. Nothing is sent if that key event is cancelled.
- **Event fields:** `button` -1, `buttons` 0.
- **Target and point:**
  - focused text control: the caret at the start of the selection, halfway down;
  - other focused element: the middle of its box;
  - nothing focused: (1, 1) and whatever is hit there.
  - All points are truncated to whole pixels.
- **Code:** `Document::dispatch_keyboard_contextmenu` (pointer_dispatch.rs) and `Engine::selection_start_client_rect`. The platform now maps winit's ContextMenu key.
- **Evidence:** `capture_contextmenu_oracle.py` gained a textarea, an odd-sized box and three cancelled-key cases. `contextmenu_oracle.rs` replays all 12 key scenarios against pinned Windows Chrome 147.
- **Gap:** in a single-line `input` the caret x is 1px right of Chrome's (336 vs 335). The textarea matches exactly; the cause is unknown.
- **Not captured:** the timing on Linux, where Div uses the same moments as on Windows.

## Clicked select

- **Focus:** a `select` (drop-down, `size` or `multiple`) clicked into focus matches `:focus-visible`. It is a new line in `focus_visible`; the rule is in `div-engine/src/select_input.rs`.
- **Hit testing:** the click capture showed two more differences, now fixed:
  - a closed drop-down hit-tested its `option`, where Chrome hits the `select`;
  - a press on a listbox option focused the option, where Chrome focuses its `select` (`press_focus_owner`).
- **Evidence:** the click-focus capture gained a listbox and a multiple select.
- **Gap lists:** `link_focus.rs` drops the select gap, and `forms_activation_oracle.rs` drops `label_select/0/focus_visible`.

## Follow-ups

- `has_focus_semantics` (focus_navigation.rs) now has `|| self.is_link(handle)` twice, from a merge. It is harmless, and that file takes added lines only.
