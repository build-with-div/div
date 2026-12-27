# Form controls and command menus under change, 26 December 2026

Ten faults that a review found, each with a test that fails without its repair.

- Undo after a form reset and a new default value no longer applies old steps to the new text (it could panic).
- An open select list chooses the option its row showed, also when options came or went meanwhile. One that was built again is found by its text, if no other has the same. An option that left or was disabled is not chosen.
- `on_form_reset` callbacks go with their control, not at the next reset of some form.
- A window that loses the focus ends a composition in an editing host: the preview stays as one undo step and `compositionend` comes last, as recorded for a text field.
- `set_value_as_number` refuses an infinite number, as HTML does with a `TypeError`. Dates count at most 10^18 days from 1970, so a huge number no longer hangs a date, week or date-and-time field.
- A suggestion replaces all text of an email field, the spaces around the address included.
- A command menu may lose items and groups while a search is typed.
- A combobox opens with its first item active again, wherever the pointer went as the list faded. (A second click on the fading list chooses nothing; that came with the closing menus.)
- A page stays blocked until the last modal popup lets go of it (a select inside a modal popover); that came with the nested popups.
- `CommandDialog` forgets its search once it has closed, unless the caller holds the search.

Verify: `cargo test -p divui --features async,testing --test form_controls_under_change`, `cargo test -p div-engine --lib`, `cargo test -p div-components`.

Gaps:
- An open select list still shows the options it opened with; Chrome shows the new ones.
- The order of a composition's end and `blur` in an editing host is taken from the recording of a text field; there is none of an editing host.
- A modal popup overwrites an inline `pointer-events` that the application set on the body, and removes it at the end, as before.

Sources: original work.
