# Context Menu on Div's keyboard contextmenu (components, 25 December 2026)

- **What changed:** Div now sends `contextmenu` from the keyboard itself (engine/keyboard-contextmenu 7cc1abb, merged into this branch), as pinned Chrome 147 on Windows does:
  - Shift+F10 sends it after its keydown, the context menu key after its keyup;
  - the point is the focused element's centre or a text field's caret, in whole pixels;
  - the event has no button.
- **Workaround dropped:** the Context Menu's own keydown/keyup listeners are gone. Its one `contextmenu` listener opens with the first item focused when the event has no button (keyboard), and on the content for a secondary press.
- **Gap closed:** the caret x for a focused text field (the engine's point). The engine names a remaining 1px difference in single-line inputs.
- **Test:** `shift_f10_and_the_menu_key_open_it_from_the_focused_element` passes unchanged in its key sequence. It now expects the truncated centre, as Chrome's integer client coordinates give.
- **Verification:**
  - `div.py cargo --windows gallery-nav test -p div-components --lib`: 213 passed, 2 ignored (engine gaps), 2 failed (`primitives::toggle`, from big/more-components);
  - `test -p components-gallery`: 9 + 1 passed.
- **Depends on:** engine/keyboard-contextmenu.
- **Needs census:** no.
