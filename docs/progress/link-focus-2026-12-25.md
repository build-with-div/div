# Link focus and click focus facts (engine track, 25 December 2026)

Branch `engine/link-focus`, from `next` fa44d1e.

## Change

- `Engine::is_link` (`div-engine/src/links.rs`) is true for an HTML `a` or `area` with an `href`.
- One added line in `focus_navigation.rs` (`has_focus_semantics`) makes links focusable: by click, by script and by Tab. That file waits for its replacement.
- Enter clicks a focused link (`forms.rs`, `EnterKeyAction::Click`); Space doesn't.
- divui settles focus when `href` changes, so a link that loses its `href` loses focus.
- `div-components` `hover_card::a_link_trigger_takes_focus` is no longer ignored, and now checks that the link has focus.

## Capture

- Script: `tools/qualification/capture_click_focus_oracle.py`, run in pinned Chrome 147 for Windows, with the page emulated as focused.
- Output: `tests/fidelity/fixtures/click-focus-v1/chromium-windows.json`.
- Replayed by `divui/tests/link_focus.rs`: 5 tests pass, run through the kit on Windows.

Click focus and `:focus-visible` after one mouse click:

| element | focused after click | `:focus-visible` |
| --- | --- | --- |
| `a[href]` | yes | no |
| `a` without `href` | no (body) | no |
| `select` | yes | yes |
| `summary` | yes | no |
| editing host (`contenteditable`) | yes | yes |
| `iframe` | yes (the `iframe`) | no |
| `div tabindex=0` | yes | no |
| `div tabindex=-1` | yes | no |
| `button` | yes | no |
| `area[href]` | yes | no |

Every element that takes focus has it after the press, before `pointerup`.

Popover source:

- `showPopover({source: button})`, then a press on that button: Chrome light-dismisses it, with `beforetoggle` just before `pointerup`.
- If the button's click listener toggles the popover, the following click shows it again.
- A `popovertarget` button doesn't light-dismiss its popover; its click hides it. Div does the same in all three cases.

Keys on a focused link: Enter fires `click`, Space doesn't.

## Named gaps (Div differs)

- No `iframe`.
- No image maps, so `area` is never hit.
- No editing hosts.
- A clicked `select` doesn't match `:focus-visible` (already listed in `forms_activation_oracle`).
- Links don't navigate.
