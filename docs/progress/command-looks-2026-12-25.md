# Command and Combobox looks (components, 25 December 2026)

- **Command:** styled `Command*` parts over the command primitive, from the pinned `command.tsx` (shadcn@4.23.0, 96da9cc, MIT). Root `flex h-full w-full flex-col overflow-hidden rounded-md bg-popover`. Input wrapper `flex h-9 items-center gap-2 border-b px-3` with Lucide's search icon (`size-4 opacity-50`). Input `h-10 py-3 bg-transparent`. List `max-h-[300px] scroll-py-1 overflow-y-auto`. Empty `py-6 text-center text-sm`. Group `p-1`, heading `px-2 py-1.5 text-xs font-medium text-muted-foreground`. Separator `-mx-1 h-px bg-border`. Item `gap-2 rounded-sm px-2 py-1.5 text-sm`, accent when `data-selected`, `opacity-50` when disabled. Shortcut `ml-auto text-xs tracking-widest`.
- **Combobox:** follows the pinned `examples/combobox-demo.tsx`. A popover whose trigger is an outline button (`role="combobox"`, `w-[200px] justify-between`) showing the label or a placeholder. Its content is `w-[200px] p-0` holding a Command. Each item ends with a check, `ml-auto`, at `opacity-100` when chosen and `opacity-0` otherwise. Choosing the chosen item clears it.
- **Primitive fixes:** closing a combobox makes the first item active again, as cmdk does when it mounts. A styled item's `display: flex` lives in its class, because the primitive hides a filtered item with an inline `display: none`.
- **Icons:** `Icon::Search` from the vendored `search.svg`, and a `circle` shape with its own centre. A new test checks every icon against its vendored Lucide file.
- **Gallery:** "Command" and "Combobox" pages. The Combobox is opened in the pictures.
- **Gaps:**
  - **Engine:** a flex column with `height: 100%` inside an auto-height block lays out 0px tall (CSS 2 §10.5 makes the height auto). So the Command's list collapses, on its page and inside the Combobox card. Reported to the engine lane with a repro. The test for it is ignored.
  - **Icons:** the trigger's `ChevronsUpDown` is not drawn, because `chevrons-up-down.svg` is not vendored.
  - **Not built:** `CommandDialog`.
- **Verify:** `div.py cargo --windows gallery-nav test -p div-components --lib`: 228 passed, 3 ignored. `test -p components-gallery`: the 9 gallery tests pass. `card_section` fails on `next` as well (`LegacyLines` vs `Lines`), which is not from this change.
