//! The input fixtures of `tests/fidelity/components/reference/fixtures.tsx`.

use div::prelude::*;
use div_components::{Input, InputProps};

use super::Fixture;

/// The fixtures, in the order of fixtures.tsx, with whether each draws
/// text.
pub(crate) const FIXTURES: &[(&str, Fixture, bool)] = &[
    ("input-placeholder", input_placeholder, true),
    ("input-value", input_value, true),
    ("input-disabled", input_disabled, true),
    ("input-invalid", input_invalid, true),
];

/// The fixtures of `traceFixtures` in fixtures.tsx, which `trace` runs.
pub(crate) const TRACE_FIXTURES: &[(&str, Fixture)] = &[
    ("input-placeholder", input_placeholder),
    ("input-disabled", input_disabled),
];

// The input fixtures of fixtures.tsx: an email input in a 256px wide column.

fn input_example(
    placeholder: Option<&'static str>,
    default_value: Option<&'static str>,
    disabled: bool,
    invalid: bool,
) -> ViewNode {
    view! {
        <div style:width="256px">
            <Input
                input_type={"email"}
                placeholder={placeholder}
                default_value={default_value}
                disabled={disabled}
                invalid={invalid}
            />
        </div>
    }
}

fn input_placeholder() -> ViewNode {
    input_example(Some("Email"), None, false, false)
}

fn input_value() -> ViewNode {
    input_example(None, Some("name@example.com"), false, false)
}

fn input_disabled() -> ViewNode {
    input_example(Some("Email"), None, true, false)
}

fn input_invalid() -> ViewNode {
    input_example(None, Some("name@example"), false, true)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::trace::*;
    use crate::*;

    #[test]
    fn a_focused_input_draws_the_focus_ring() {
        let app = mount_page(
            "input-placeholder-light",
            input_placeholder,
            true,
            Theme::LIGHT,
            800.0,
            600.0,
            1.0,
        )
        .unwrap();
        let document = app.document();
        document.update_all().unwrap();
        let (_, input) = slotted(document, false).unwrap().remove(0);
        let ring = |input: &Element| {
            let style = input.computed_style().unwrap();
            let border = style.border_top_color;
            (style.box_shadow.len(), border)
        };
        let (layers, resting_border) = ring(&input);
        assert_eq!(layers, 1, "shadow-xs only");

        perform(document, false, &serde_json::json!({"press": "Tab"})).unwrap();
        document.update_all().unwrap();
        assert!(input
            .is_same_node(&document.focused_element().unwrap().unwrap())
            .unwrap());
        let (layers, focused_border) = ring(&input);
        assert_eq!(layers, 2, "the 3px ring over shadow-xs");
        assert_eq!(
            focused_border,
            div::typed_style::StyleColor::Resolved(Theme::LIGHT.ring.color())
        );
        assert_ne!(focused_border, resting_border);

        input.blur().unwrap();
        document.update_all().unwrap();
        assert_eq!(ring(&input), (1, resting_border));
    }
}
