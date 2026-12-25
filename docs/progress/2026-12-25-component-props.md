# Component props that follow a signal, and a complete Button

25 December 2026. `div-components`.

- `BoolProp`: `disabled` and `invalid` take a `bool`, a `Signal<bool>`, a `Memo<bool>` or a closure, on Button, Input,
  Textarea, Select, Checkbox, Switch, Radio Group and its items, Toggle, Toggle Group and its items, Tabs triggers,
  Slider, Field and the items of the three menus. Every call with a plain `bool` still compiles. The option structs
  keep `disabled: bool`; the states have `disable_while`.
- Button: `icon`, `icon-xs`, `icon-sm`, `icon-lg`; the size of icons inside; the narrower padding beside an icon; the
  invalid look; `label` and `id`; every prop but the children is optional. In the dark theme an outline button keeps
  its border colour when focused or invalid, as in Chrome.
- Badge: a link with `href`, with hover, focus and invalid styles, and 12px icons. Label: faded after a disabled
  checkbox or switch, and in a disabled group or `Field`. Input and Textarea: 16px text below 768px; the placeholder
  and Input's selection are style rules.
- `divui`: `Element::computed_cursor`. A text field paints its selection in the colors of the `::selection` rules on it or
  around it; before, no rule reached a field. Its default highlight is now translucent, as in Chrome and in page text.

Evidence: `tests/fidelity/fixtures/component-states-v1`, 372 pages in pinned Chrome 147 on Linux, captured twice by
`tools/qualification/capture_component_states_oracle.py` with shadcn/ui's class lists. `component_states.rs` compares
the computed values and boxes of all of them; `reactive_props.rs` tests focus, clicks, form data and look.
`text-control-selection-v1`: 28 pages of a field with a selection, by `capture_text_control_selection_oracle.py`;
`text_control_selection.rs` compares two pixels of each run of one color 3px or wider. The accessibility cases with icons were captured again.

Verify: `cargo test -p div-components --test component_states --test reactive_props --test accessibility_tree` and
`cargo test -p divui --features testing --test text_control_selection`.

Named gaps:

- `LucideIcon` never shrinks; in Chrome an icon shrinks in a component without `shrink-0` for it (a Badge). The only
  entry of `GAPS` in the state test.
- Not built: Button as a link (`asChild`), the `file:` styles of a file input.
- An open select list stays open when its trigger becomes disabled.
- Still a plain `bool`: `disabled` of Command and Combobox items, and of Navigation Menu, Accordion and Collapsible.
- `Field disabled` also disables the control. That is Div's addition; shadcn/ui only fades the label.
- Selected text that isn't in the focused field isn't highlighted, as before; Chrome was not captured for it.
- All captures here are from Linux. The state cases compare computed values, boxes and four field colours. No picture of
  the new icon sizes is compared, because new reference pages need a package install.
- Existing pages change: icons in buttons, fields narrower than 768px, faded labels, dark outline buttons in focus.
- Clean-up: the captured dark outline border needs a fact row in the ledger; its id comes from the orchestrator.

## Sources

Reimplements shadcn/ui 4.23.0 class lists (MIT, listed in `licensing/ledger.toml` as "shadcn/ui component and theme
sources"). The rest is original work, from the captures above.
