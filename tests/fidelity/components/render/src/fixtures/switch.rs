//! The switch fixtures of `tests/fidelity/components/reference/fixtures.tsx`.

use div::prelude::*;
use div::typed_style::{parse_literal, StyleProperty};
use div_components::primitives::{SwitchOptions, SwitchState};
use div_components::{Switch, SwitchProps, SwitchSize};

use super::Fixture;

/// The fixtures, in the order of fixtures.tsx, with whether each draws
/// text.
pub(crate) const FIXTURES: &[(&str, Fixture, bool)] = &[
    ("switch-unchecked", switch_unchecked, false),
    ("switch-checked", switch_checked, false),
    ("switch-disabled", switch_disabled, false),
    ("switch-disabled-checked", switch_disabled_checked, false),
    ("switch-sm-unchecked", switch_sm_unchecked, false),
    ("switch-sm-checked", switch_sm_checked, false),
];

/// The fixtures of `traceFixtures` in fixtures.tsx, which `trace` runs.
pub(crate) const TRACE_FIXTURES: &[(&str, Fixture)] = &[
    ("switch-unchecked", switch_unchecked),
    ("switch-disabled", switch_disabled),
];

// The switch fixtures of fixtures.tsx: one switch in a flex row. The static
// pages hold the hidden form input Radix renders after the switch on the
// server (`SwitchBubbleInput`, which the browser removes outside a
// `<form>`). The component does not build it (RFC 0003, until forms), so
// the fixture adds the same invisible input, to keep the element trees the
// same for the geometry comparison.

fn switch_example(size: SwitchSize, checked: bool, disabled: bool) -> ViewNode {
    let state = SwitchState::new(SwitchOptions {
        default_checked: checked,
        disabled,
        ..SwitchOptions::default()
    });
    view! {
        <div style:display="flex">
            <Switch state={state} size={size} />
            {ViewNode::Element(bubble_input(checked))}
        </div>
    }
}

/// Radix's server-rendered `SwitchBubbleInput`: `<input type="checkbox"
/// aria-hidden="true" tabindex="-1" style="position:absolute;
/// pointer-events:none;opacity:0;margin:0;transform:translateX(-100%)"
/// value="on">`, `checked` when the switch is.
pub(crate) fn bubble_input(checked: bool) -> Element {
    let input = Element::create(&current_document(), "input").expect("create an input");
    for (name, value) in [
        ("type", "checkbox"),
        ("aria-hidden", "true"),
        ("tabindex", "-1"),
    ] {
        input.set_attribute(name, value).expect("set an attribute");
    }
    if checked {
        input.set_attribute("checked", "").expect("set checked");
    }
    input.set_attribute("value", "on").expect("set value");
    for (name, value) in [
        ("position", "absolute"),
        ("pointer-events", "none"),
        ("opacity", "0"),
        ("margin", "0"),
        ("transform", "translateX(-100%)"),
    ] {
        let property = StyleProperty::from_css_name(name).expect("a CSS property");
        let parsed = parse_literal(property, value).expect("a CSS value");
        input.set_property(property, parsed).expect("set a style");
    }
    input
}

fn switch_unchecked() -> ViewNode {
    switch_example(SwitchSize::Default, false, false)
}

fn switch_checked() -> ViewNode {
    switch_example(SwitchSize::Default, true, false)
}

fn switch_disabled() -> ViewNode {
    switch_example(SwitchSize::Default, false, true)
}

fn switch_disabled_checked() -> ViewNode {
    switch_example(SwitchSize::Default, true, true)
}

fn switch_sm_unchecked() -> ViewNode {
    switch_example(SwitchSize::Sm, false, false)
}

fn switch_sm_checked() -> ViewNode {
    switch_example(SwitchSize::Sm, true, false)
}

#[cfg(test)]
mod tests {
    use crate::trace::*;

    #[test]
    fn space_and_enter_toggle_the_focused_switch() {
        let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../traces.json");
        let result = trace(path, "switch-keyboard").unwrap();
        let checked: Vec<(&str, &str)> = result["snapshots"]
            .as_array()
            .unwrap()
            .iter()
            .map(|snapshot| {
                let switch = &snapshot["elements"][0];
                assert_eq!(switch["name"], "switch#0");
                (
                    snapshot["focused"].as_str().unwrap(),
                    switch["attributes"]["aria-checked"].as_str().unwrap(),
                )
            })
            .collect();
        // Ready, Tab, Space, Enter, Space.
        assert_eq!(
            checked,
            [
                ("body", "false"),
                ("switch#0", "false"),
                ("switch#0", "true"),
                ("switch#0", "false"),
                ("switch#0", "true"),
            ]
        );
    }

    #[test]
    fn a_disabled_switch_stays_off() {
        let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../traces.json");
        let result = trace(path, "switch-disabled").unwrap();
        for snapshot in result["snapshots"].as_array().unwrap() {
            assert_eq!(snapshot["focused"], "body");
            let switch = &snapshot["elements"][0]["attributes"];
            assert_eq!(switch["aria-checked"], "false");
            assert_eq!(switch["data-state"], "unchecked");
            assert_eq!(switch["data-disabled"], "");
        }
    }
}
