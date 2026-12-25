# Headless Context Menu on the menu primitive (components, 25 December 2026)

- **What this is:** `MenuState::attach_context_trigger(area, disabled)` makes the dropdown's menu code open from an area, as shadcn/ui's `ContextMenu`. Everything after opening is the same menu: items, checkbox and radio items, submenus, typeahead, keys and choosing. It has behaviour only: no look, no styled parts and no gallery section until the pinned shadcn files are recorded.
- **Opening:**
  - a `contextmenu` event (secondary click) opens it at the pointer and focuses the menu;
  - Shift+F10 or the context menu key, on the area or anything focused in it, opens it at the focused element's lower-left corner and focuses the first item. That point is my choice; Chrome's keyboard point is not recorded.
- **Placement:** 2px right of the point with its top at the point, flipped left and shifted up into the window when needed.
- **ARIA:** the area gets only `data-state` (and `data-disabled`); it is not a button, so no `aria-expanded`. The content has no `aria-labelledby`.
- **Closing:** a press anywhere outside the menu closes it, the area included. A secondary press inside the area's box moves the menu there: while the menu is modal the body takes no pointer events, so Div sends that press's `contextmenu` to the root, the common ancestor of the press and release targets. Closing returns focus to where it was before opening.
- **Shared code:**
  - `popup.rs` gains a point anchor (`set_point`) and an area trigger (`detach_trigger`: presses on it are outside, and focus returns to the element focused before);
  - `Popup::show` passes the press to its callback;
  - `keys.rs` names F10 and the context menu key (93).
- **Not built:** opening on a touch long-press.
- **Tests:** five, through the public API: the pointer opening and its ARIA; the flip and shift; Shift+F10, the menu key, focus return and choosing; outside presses and moving; a disabled area.
- **Verification:**
  - `div.py cargo --windows gallery-nav test -p div-components --lib`: 166 passed, 1 ignored (the link focus gap).
  - `test -p components-gallery`: 9 passed.
- **Needs census:** no.
