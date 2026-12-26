# 2026-12-26 — Popups inside popovers, and menus that are closing

## Popups inside popovers

- **What an app saw:** a select, dropdown menu, context menu or tooltip in a `PopoverContent` or `HoverCardContent` showed under the card, and a press on an option closed the popover.
- **Cause:** the list was mounted on the body, or in the dialog around the popover. A showing popover is in the top layer, above both. The list was also outside the popover's subtree, so the popover took the press for one outside it.
- **Repair:** a list, menu or tooltip is mounted in the nearest top-layer element it opens from, a popover as well as a modal dialog. In a popover its wrapper is a manual popover too, so a transform, filter or `overflow` on the card neither moves nor clips it. It goes before the card's children, so `space-y-*` and `divide-y` classes, which style every child but the last, leave the card's layout alone.
- **The same fault nearby, repaired:** a context menu whose area holds a popover or a dialog opened under it (it now opens from the element that was pressed); a press beside an open list closed the popover with the list (now the list alone); a list still open when its popover or dialog closed went on keeping the pointer from the page; a choice in a modal popover's select ended the popover's hold on the page.

## Menus that are closing

- **What an app saw:** after "Rename" showed and focused a field, a small move of the mouse took the focus away again. A fast double click ran an item twice.
- **Cause:** the closing menu stays mounted for its 150 ms exit animation, and its items went on answering the pointer.
- **Repair:** a closing menu or submenu lets the pointer through to the page, as the select's list does, and its items ignore pointer moves, leaves and clicks.
- **The same fault nearby, repaired:** the second click of a double click on a combobox item cleared the value the first one chose.

## Basis

HTML's top layer (CSS Positioned Layout 4, "Top Layer": a top-layer element is laid out in the viewport and no ancestor clips it), the UA rule for `[popover]` in HTML's rendering section, and the documented behaviour of Radix's `DismissableLayer`. No new Chrome recording was made.

## Tests

`src/nested_popup_tests.rs` and `src/closing_menu_tests.rs` in `div-components`.

On Windows: 194 unit tests of the primitives and the components that use them passed, and 69 tests in 12 of the crate's integration targets (`accessibility_tree`, `component_states`, `semantic_components`, `navigation_components`, `press_focus_ring`, `pinned_select`, `reactive_props`, `shadcn_classes`, `page_theme`, `disabled_follows_signal`, `disclosure_controls`, `readme`). Not run: the crate's other tests, Linux, and a pixel comparison.

## Left

- In a dialog, a list or tooltip is still a plain fixed element after the content's children, as before: a transform or filter with `overflow` on the dialog clips it, and a `space-y-*` class on `DialogContent` sees it as the last child.
- Escape closes a tooltip and the popover around it together; Radix closes the topmost layer only.
- The second press of a double click on a menu item goes to the page under the menu, as with the select.

## Sources

Original work.
