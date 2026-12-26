//! Radio group examples: three options beside their labels with one
//! disabled, and an invalid group.

use div::prelude::*;
use div_components::primitives::{RadioGroupOptions, RadioGroupState};
use div_components::{
    Label, LabelProps, RadioGroup, RadioGroupItem, RadioGroupItemProps, RadioGroupProps,
};

/// An item beside its label, as shadcn's example lays them out
/// (`flex items-center gap-3`, the label's `for` naming the item).
fn option(
    group: &'static str,
    value: &'static str,
    text: &'static str,
    disabled: bool,
    invalid: bool,
) -> ViewNode {
    // Ids are unique per panel: each theme's panel builds its own groups.
    let id = format!(
        "{group}-{value}-{}",
        if div_components::current_theme().dark {
            "dark"
        } else {
            "light"
        }
    );
    let label = view! { <Label>{text}</Label> };
    if let ViewNode::Element(element) = &label {
        element
            .set_attribute("for", &id)
            .expect("set the label's for");
    }
    view! {
        <div style:display="flex" style:align-items="center" style:gap="12px">
            <RadioGroupItem value={value} disabled={disabled} invalid={invalid} id={id} />
            {label}
        </div>
    }
}

/// The radio group section of one theme's panel.
pub fn section() -> ViewNode {
    let plan = RadioGroupState::new(RadioGroupOptions {
        default_value: Some("comfortable".into()),
        ..RadioGroupOptions::default()
    });
    let invalid = RadioGroupState::new(RadioGroupOptions::default());
    let groups = vec![
        view! {
            <RadioGroup state={plan}>
                {option("spacing", "default", "Default", false, false)}
                {option("spacing", "comfortable", "Comfortable", false, false)}
                {option("spacing", "compact", "Compact", true, false)}
            </RadioGroup>
        },
        view! {
            <RadioGroup state={invalid}>
                {option("terms", "accept", "Accept", false, true)}
                {option("terms", "decline", "Decline", false, true)}
            </RadioGroup>
        },
    ];
    view! {
        <div
            style:display="flex"
            style:flex-wrap="wrap"
            style:align-items="flex-start"
            style:gap="48px"
        >
            {groups}
        </div>
    }
}
