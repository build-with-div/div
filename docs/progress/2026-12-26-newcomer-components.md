# The component pages, read as a newcomer (26 December 2026)

- `components.mdx` showed four components. It now also covers imports, properties, state, forms, dialogs, tables, toasts, icons, colors and dark mode.
- New guide, `docs/guides/shadcn.mdx`: a page moved from React, Tailwind and shadcn/ui.
- Corrected: the theming guide named `with_theme` as the dark mode switch; the views page said attributes don't follow signals and described old rules for component properties; the start page announced a shadcn/ui tutorial, but the tutorial has none.
- Every Rust block of the two pages is a part of `crates/div-components/tests/site_page.rs`, which also uses the forms, dialog, table, toast and switches. Code inside sentences and tables was read against the source, not compiled.
- Check: `cargo test -p div-components --test site_page` and `cargo test -p divui --features async,http,testing,dialog,menu --test site_pages`.

Named gaps in the code, not changed here:

- `css` on `Card`, `TableHead`, `TableCell`, `Progress` and `Skeleton`, `selected` on `TableRow` and `input_type` on `Input` are required; shadcn/ui has defaults.
- Most components take no `css`, and none takes a class.
- `placeholder` and `default_value` of `Input` and `Textarea` are `&'static str`, and there is no property for a live value.
- A state with a signal but no callback never changes, without a warning.
- `div_components::*` and `div_components::primitives::*` both have `Dialog` and its parts, so using both imports is an error.
- A closed `Dialog` stays in the document and keeps what its fields hold; Radix removes the content.
- `Icon` has 17 icons. `TableCell` has no `colspan`.
- Two compile errors of `view!` for component tags have a long run of spaces in the message (`gen_component_call_expr`).
- The `signup` example styles the body by hand instead of using `PRESET`.
