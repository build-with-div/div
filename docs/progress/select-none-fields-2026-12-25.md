# select-none and wide fields (components, 25 December 2026)

- **select-none:** `user-select: none` is added where the recorded shadcn classes have `select-none`. Label and Avatar already had it. Now also:
  - Dropdown Menu's items: plain, checkbox, radio, and the sub-trigger, which shares the item classes;
  - Select's items;
  - Avatar's badge.

  The "Not built" notes about it in `dropdown_menu.rs`, `select.rs` and `avatar.rs` are gone. The vendored `button.tsx` and `tabs.tsx` have no `select-none`, so Button and Tabs stay as they are. The new headless menus get it with their styled parts.
- **Test:** `select_none_tests.rs` presses Ctrl+A on a page with these components open. The selection keeps the plain text and leaves out their text. It fails when the item rule is removed (checked).
- **Gallery:** Dialog and Sheet use `wide_field`, which fills the content's width; `field` keeps 256px elsewhere.
  - Dialog fields measure 409–871px, the content's padding edges. Sheet fields measure 913–1264px, inside its 16px padding.
  - The gap between label and input stays 6px: the examples' classes are not recorded.
- **Measured:** the Sheet's close button centre is at (1256, 24), matching `top-4 right-4`. The Dialog's is at (847, 353), 25px too far in: the layout engine's grid fault, fixed on fix/layout-two. Its test follows when that is in `next`.
- **Also:** the engine lane made links focusable (32bb5d0f), so the hover card focus test no longer sets a tabindex.
- **Verification:**
  - `div.py cargo --windows gallery-nav test -p div-components --lib`: 191 passed;
  - `run -p components-gallery`: 56 PNGs; dialog-open-light and sheet-open-light inspected.
- **Needs census:** no.
