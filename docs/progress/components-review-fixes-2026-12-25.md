# Components review: ten findings fixed (components, 25 December 2026)

Review: `C:\div-out\swarm\reviews\components.json`. All ten findings held up; none were refuted. Each is fixed with a test:

1. **A long list jumped back to the top.** The popup's scroll listener now ignores scrolls inside the popup. `place()` keeps the content's and its viewport's scroll offsets. Test: `select::a_long_list_keeps_its_scroll`; it fails on the old `popup.rs`.
2. **A menu or select disposed while open stayed, with the body at `pointer-events: none`.** `on_cleanup` calls the new `Popup::dispose`. `choose` now closes before it runs the action or sets the value. Tests: `a_menu_disposed_while_open_leaves_nothing_behind`, `a_select_disposed_while_open_leaves_nothing_behind`.
3. **Select, menu and tooltip didn't work inside a modal dialog.** The popup and the tooltip now mount in the open modal `dialog` holding their trigger (`top_layer_of`). Positions are corrected by the dialog's origin, because DialogContent's transform makes it the containing block. Tests: `a_select_in_a_dialog_opens_in_the_dialog` (placement, focus, choosing), `a_tooltip_in_a_dialog_shows_in_the_dialog`.
4. **Custom themes shared the built-in themes' rules.** `theme_name` takes the whole `Theme`. The built-in themes keep `light` and `dark`; any other theme adds a hash of its tokens. Test: `states::a_custom_theme_gets_its_own_rules`.
5. **A tooltip disposed while open stayed, and the next Escape panicked.** The tooltip content has an `on_cleanup` that unmounts it. Escape and frame callbacks in the tooltip, menu and select read through `try_get`. Test: `a_tooltip_disposed_while_open_leaves_nothing_behind`.
6. **A select with rebuilt or late options showed the placeholder.** Options remove their record on cleanup, `option_text` skips dead entries, and `SelectItem` refreshes the value text once mounted. Test: `options_built_later_or_again_name_the_value`.
7. **Focus was lost after a dialog opened from a menu item.** Closing before the action (see 2) puts focus on the trigger first. Test: `a_dialog_opened_from_an_item_returns_focus_to_the_trigger`.
8. **SheetTitle was drawn at 1.5em.** It now sets preflight's `font-size: inherit` as a typed CSS-wide keyword. Test: `the_title_takes_the_sheet_font_size`.
9. **An infinite Progress value panicked.** No transform is set then, so the bar shows full, as shadcn's invalid `translateX(--Infinity%)` does in Chrome. Test: `an_infinite_value_shows_a_full_bar`.
10. **`at_sm` leaked media-query listeners.** The listener is removed on cleanup. Test: `a_disposed_part_stops_listening_to_the_breakpoint`.

**Verification:** `div.py cargo --windows gallery-nav test -p div-components --lib`: 140 passed, 1 ignored (the radio-dot engine gap from the icons change). `test -p components-gallery`: 8 passed.

**Needs census:** no. No resting style changed except SheetTitle's size, and no census page shows a sheet.
