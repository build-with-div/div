# Alert Dialog and Sheet (components, 25 December 2026)

- **Alert Dialog** (`crates/div-components/src/alert_dialog.rs`): shadcn's `AlertDialog` parts, `AlertDialogSize::{Default, Sm}`. It is built on a new `DialogState::alert_content()`: role `alertdialog`, and a backdrop press doesn't close it (APG "Alert and Message Dialogs"). Cancel gets `autofocus`, so opening focuses it, as in Radix. The content's size reaches the header and footer through context (shadcn's `group-data-[size]` variants).
- **Sheet** (`sheet.rs`): shadcn's `Sheet` parts on the dialog, pinned to a `SheetSide`.
  - Right and left: full height, 75% wide, at most 24rem from `sm`.
  - Top and bottom: full width, as tall as the content.
  - The border is on the inner edge, and the corner close button is the dialog's.
- **Gallery:** two alert dialogs (the default size; a small one with a destructive action) and a sheet per side.
- **Tests:** `cargo test -p div-components --features divui/async --lib` 73 passed (4 alert-dialog and 4 sheet tests new). `cargo test -p components-gallery --features divui/async` 4 passed. I looked at a render of the open right sheet.
- **Engine gap (found here):** in a scrolled document, a `position: fixed` box is reported by `bounding_rect()` and hit-tested as if it scrolled with the page, though it paints in the right place. In a scrolled gallery, a press on an open dialog lands on its backdrop and closes it. Two failing tests reproduce it; they are not in this branch, because the fix belongs to the engine. The gallery tests press dialog buttons from the keyboard.
- **Other gaps:**
  - No animations.
  - No `AlertDialogMedia`.
  - The X icon isn't drawn.
  - `repeat()` is written out as two tracks (Div's literals lack it).
  - The `sr-only` label isn't clipped (no blockification of absolute boxes, no `clip-path`).
- **Needs census:** no. These are new components.
