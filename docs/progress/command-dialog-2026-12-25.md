# CommandDialog (2026-12-25)

`CommandDialog` follows shadcn/ui `command.tsx` at shadcn@4.23.0 (vendored,
MIT) and lives in `crates/div-components/src/command.rs`:
- A `Dialog` whose title (default "Command Palette") and description
  (default "Search for a command to run...") sit in an `sr-only` header. Div
  has no `clip-path` yet, so the 1px box clips it.
- `DialogContent` is `overflow-hidden p-0`, through a `BareContent` context
  that only `CommandDialog` provides, and keeps its X unless
  `show_close_button` is false.
- Inside it, the Command parts take the dialog's classes:
  - the input wrapper and the input are `h-12`;
  - the input's icon and the items' icons are `h-5 w-5`;
  - items are `py-3`;
  - groups are `px-2`, and `pt-0` after a group that is not hidden.
- The last rule depends on which groups the search hides, so it is a
  stylesheet (`~` and `:not([hidden])`). Dialog groups set no inline
  `padding-top`, because `remove_property` does not undo a longhand set
  through the `padding` shorthand.
- The gallery's Command page has a button that opens the palette.

Verification: `cargo test -p div-components --lib -- command::` gives 14
passed and 1 ignored (the ignored test waits for fix/flex-percent). The new
`the_command_dialog_has_the_pinned_sizes` checks every size above, and
checks that the sibling rule follows a search that hides the first group.
`cargo test -p components-gallery --bin components-gallery` gives 9 passed.

Gap: no Chrome reference, because cmdk is not in the reference lockfile.
