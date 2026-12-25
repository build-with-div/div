# Dropdown submenus, four-sided popup placement (components, 25 December 2026)

- **Submenus:** `DropdownMenuSub`, `DropdownMenuSubTrigger` and `DropdownMenuSubContent`, over a new `MenuState::sub` and `sub_trigger` in the menu primitive. Written from the APG "Menu and Menubar" pattern; classes from the brief's new-york-v4 lists (M0001).
  - Keyboard: ArrowRight, Enter and Space open a submenu on its first item; ArrowLeft and Escape close it and focus its trigger; Tab and choosing an item close every menu.
  - Pointer: hovering the trigger opens the submenu without moving focus. Moving over another item closes it, except within the pointer grace area: for 300 ms after leaving the trigger, the polygon from the last point over the trigger to the submenu's box.
  - Placement: the submenu sits on the trigger's right with its first item level with the trigger, and flips left when it fits only there. It is mounted inside the parent's popup.
- **`popup.rs`:**
  - Places on any side, with flip and shift (`place_box`). The fixed origin is always measured, so popups in a top-layer dialog and nested popups need no special case.
  - Keeps its document, so disposing as the app goes away (no current document) no longer panics. The three disposal tests now dispose outside any document; the gallery reproduced the panic with a menu left open.
- **Fix:** item indicators (the dropdown's checks and dots, the select's check) hid only on the `svg` itself, so every radio dot showed. A new `Target::DescendantWhile` puts the condition on the item. The test fails on the old rule.
- **Gallery:** the Dropdown Menu section has an "Invite users" submenu, with a test.
- **Verification:**
  - `div.py cargo --windows gallery-nav test -p div-components --lib`: 146 passed, 1 ignored (the radio dot, waiting for engine/button-centre).
  - `test -p components-gallery`: 9 passed.
  - `run -p components-gallery`: rendered 42 PNGs.
  - A render with the submenu open: `F:\div-out\components\submenu-light.png`.
- **Not built:** Context Menu, Popover, Hover Card, Command and Menubar, because their class lists aren't recorded (asked for); right-to-left placement.
- **Needs census:** no.
