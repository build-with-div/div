# Headless Menubar (components, 25 December 2026)

- **What this is:** `primitives/menubar.rs` (`MenubarState`), the APG menubar pattern on the shared menu primitive, behind shadcn/ui's `Menubar`. Behaviour only: no look, no styled parts and no gallery section until the pinned shadcn files are recorded.
- **Triggers:** a `role="menubar"` holds `role="menuitem"` triggers in one tab stop (roving `tabindex`). ArrowRight and ArrowLeft move between them, wrapping; Home and End go to the first and last. Each trigger opens its menu as a dropdown's does.
- **In an open menu:**
  - ArrowRight on an item without a submenu, also inside a submenu, opens the next menu; ArrowLeft outside a submenu opens the previous one. Both wrap and focus the new menu's first item.
  - ArrowRight on a submenu's trigger and ArrowLeft in a submenu keep their submenu meaning.
- **Pointer:** once a menu is open, moving onto another trigger opens its menu without the closed one taking focus back. A press right after that keeps it open; a second press closes it.
- **Not modal:** the page keeps pointer input, and a press outside closes the menu and focuses what it lands on.
- **Shared menu code:** non-modal popups (`Popup::set_modal`), a quiet close, and a sideways-arrow hook. Dropdown and context menus stay modal.
- **Not built:** right-to-left; typeahead over the triggers.
- **Tests:** five, through the public API.
- **Verification:**
  - `div.py cargo --windows gallery-nav test -p div-components --lib`: 184 passed, 1 ignored (the link focus gap).
  - `test -p components-gallery`: 9 passed.
- **Needs census:** no.
