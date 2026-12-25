//! The checkbox fixtures of `tests/fidelity/components/reference/fixtures.tsx`.

use div::prelude::*;
use div_components::primitives::{CheckboxOptions, CheckboxState, CheckedState};
use div_components::{Checkbox, CheckboxProps};

use super::switch::bubble_input;
use super::Fixture;

/// The fixtures, in the order of fixtures.tsx, with whether each draws
/// text.
pub(crate) const FIXTURES: &[(&str, Fixture, bool)] = &[
    ("checkbox-unchecked", checkbox_unchecked, false),
    ("checkbox-checked", checkbox_checked, false),
    ("checkbox-disabled", checkbox_disabled, false),
    (
        "checkbox-disabled-checked",
        checkbox_disabled_checked,
        false,
    ),
    ("checkbox-invalid", checkbox_invalid, false),
];

/// The fixtures of `traceFixtures` in fixtures.tsx, which `trace` runs.
pub(crate) const TRACE_FIXTURES: &[(&str, Fixture)] = &[
    ("checkbox-unchecked", checkbox_unchecked),
    ("checkbox-disabled", checkbox_disabled),
];

// The checkbox fixtures of fixtures.tsx: one checkbox in a flex row, followed
// by Radix's server-rendered hidden form input (`CheckboxBubbleInput`, the
// same element as the switch's), as for the switch.

fn checkbox_example(checked: bool, disabled: bool, invalid: bool) -> ViewNode {
    let state = CheckboxState::new(CheckboxOptions {
        default_checked: CheckedState::from(checked),
        disabled,
        ..CheckboxOptions::default()
    });
    view! {
        <div style:display="flex">
            <Checkbox state={state} invalid={invalid} />
            {ViewNode::Element(bubble_input(checked))}
        </div>
    }
}

fn checkbox_unchecked() -> ViewNode {
    checkbox_example(false, false, false)
}

fn checkbox_checked() -> ViewNode {
    checkbox_example(true, false, false)
}

fn checkbox_disabled() -> ViewNode {
    checkbox_example(false, true, false)
}

fn checkbox_disabled_checked() -> ViewNode {
    checkbox_example(true, true, false)
}

fn checkbox_invalid() -> ViewNode {
    checkbox_example(false, false, true)
}

#[cfg(test)]
mod tests {
    use crate::*;

    #[test]
    fn space_toggles_the_focused_checkbox_and_enter_does_not() {
        let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../traces.json");
        let result = trace(path, "checkbox-keyboard").unwrap();
        let states: Vec<(&str, &str, usize)> = result["snapshots"]
            .as_array()
            .unwrap()
            .iter()
            .map(|snapshot| {
                let elements = snapshot["elements"].as_array().unwrap();
                let checkbox = &elements[0];
                assert_eq!(checkbox["name"], "checkbox#0");
                let indicators = elements
                    .iter()
                    .filter(|element| element["name"] == "checkbox-indicator#0")
                    .count();
                (
                    snapshot["focused"].as_str().unwrap(),
                    checkbox["attributes"]["aria-checked"].as_str().unwrap(),
                    indicators,
                )
            })
            .collect();
        // Ready, Tab, Space, Enter, Space.
        assert_eq!(
            states,
            [
                ("body", "false", 0),
                ("checkbox#0", "false", 0),
                ("checkbox#0", "true", 1),
                ("checkbox#0", "true", 1),
                ("checkbox#0", "false", 0),
            ]
        );
    }

    #[test]
    fn a_disabled_checkbox_stays_unchecked() {
        let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../traces.json");
        let result = trace(path, "checkbox-disabled").unwrap();
        for snapshot in result["snapshots"].as_array().unwrap() {
            assert_eq!(snapshot["focused"], "body");
            let checkbox = &snapshot["elements"][0]["attributes"];
            assert_eq!(checkbox["aria-checked"], "false");
            assert_eq!(checkbox["data-state"], "unchecked");
            assert_eq!(checkbox["data-disabled"], "");
        }
    }
}
