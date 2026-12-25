# Dialog, Alert Dialog and Sheet against the pinned shadcn files (components, 25 December 2026)

- **Source:** the three modules now name the vendored `tests/fidelity/components/reference/shadcn/ui/{dialog,alert-dialog,sheet}.tsx` (shadcn@4.23.0, 96da9cc, MIT) instead of the registry read on 24 December. Compared class by class: Dialog and Sheet already matched; the stale "no XIcon" note on Sheet is gone. The close buttons' `data-[state=open]:` colours are named as never applying (Radix's close button carries no `data-state`).
- **New:** `AlertDialogMedia` (`mb-2 inline-flex size-16 … rounded-md bg-muted`, direct `svg` children 32px) and the header and title rules that depend on it (`has-data-[slot=alert-dialog-media]:` rows `auto auto 1fr`, `gap-x-6`; from `sm` in the default size `row-span-2` and `col-start-2`). The gallery's small "Delete chat" dialog shows it with Lucide's `triangle-alert`.
- **Already present:** the alert dialog's `sm`/`default` sizes, and the close button's focus ring (`focus:ring-2 ring-ring ring-offset-2`, tested by `the_corner_close_button_rings_on_focus`).
- **Close button position:** new tests in dialog.rs and sheet.rs check `top-4 right-4` (16px from the padding edge). They pass with fix/layout-two (a1033712) in `next`. Picture: the X's right edge is at 878 = 895 − 1 − 16.
- **Engine gap (named, test ignored):** `media_spans_two_rows_beside_the_title_from_sm`. Div's grid auto-placement puts the description under the media instead of in the free cell of column 2, row 2. Minimal case sent to the engine lane.
- **Also:** removed an unused variable in `primitives/menu.rs`.
- **Verification:**
  - `div.py cargo --windows gallery-nav test -p div-components --lib`: 205 passed, 1 ignored (above), 2 failed. The failures are `primitives::toggle` tests from 8848f99a (big/more-components), which call `current_document()` outside a document and are untouched here;
  - `test -p components-gallery`: 9 + 1 passed; the gallery renders all pictures.
- **Needs census:** no.
