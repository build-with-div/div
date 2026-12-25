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
- `Element::computed_cursor` (`divui`).

Evidence: `tests/fidelity/fixtures/component-states-v1`, 368 pages in pinned Chrome 147 on Linux, captured twice by
`tools/qualification/capture_component_states_oracle.py` with shadcn/ui's class lists. `component_states.rs` compares
the computed values and boxes of all of them; `reactive_props.rs` tests focus, clicks, form data and look.

Verify: `cargo test -p div-components --test component_states --test reactive_props`.

Named gaps:

