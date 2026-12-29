//! Select examples: shadcn's usage example (a 180px trigger with the
//! placeholder "Theme" over Light, Dark and System), a chosen value with a
//! labelled group and a separator, a disabled select, an invalid one and
//! the small size.

use div::prelude::*;
use div_components::primitives::select::{SelectOptions, SelectState};
use div_components::{
    Select, SelectContent, SelectContentProps, SelectGroup, SelectGroupProps, SelectItem,
    SelectItemProps, SelectLabel, SelectLabelProps, SelectProps, SelectSeparator,
    SelectSeparatorProps, SelectSize, SelectTrigger, SelectTriggerProps, SelectValue,
    SelectValueProps,
};

/// The theme options, built inside a [`Select`], which they need.
fn theme_content(grouped: bool) -> ViewNode {
    if grouped {
        view! {
            <SelectContent>
                <SelectGroup>
                    <SelectLabel>"Themes"</SelectLabel>
                    <SelectItem value={"light"}>"Light"</SelectItem>
                    <SelectItem value={"dark"}>"Dark"</SelectItem>
                    <SelectItem value={"system"}>"System"</SelectItem>
                </SelectGroup>
                <SelectSeparator />
                <SelectItem value={"custom"} disabled={true}>"Custom"</SelectItem>
            </SelectContent>
        }
    } else {
        view! {
            <SelectContent>
                <SelectItem value={"light"}>"Light"</SelectItem>
                <SelectItem value={"dark"}>"Dark"</SelectItem>
                <SelectItem value={"system"}>"System"</SelectItem>
            </SelectContent>
        }
    }
}

/// One select of the theme options.
fn theme_select(
    label: &'static str,
    options: SelectOptions,
    size: SelectSize,
    invalid: bool,
    grouped: bool,
) -> ViewNode {
    let state = SelectState::new(options);
    view! {
        <Select state={state}>
            <SelectTrigger aria_label={label} size={size} invalid={invalid} width={"180px"}>
                <SelectValue placeholder={"Theme"} />
            </SelectTrigger>
            {theme_content(grouped)}
        </Select>
    }
}

/// Bare triggers, including the placeholder-only case captured in Chrome.
pub fn section() -> ViewNode {
    examples("")
}

/// The gallery supplies the field name independently of the current theme.
pub fn examples(label: &'static str) -> ViewNode {
    let theme_select =
        |options, size, invalid, grouped| theme_select(label, options, size, invalid, grouped);
    crate::row(vec![
        theme_select(SelectOptions::default(), SelectSize::Default, false, false),
        theme_select(
            SelectOptions {
                default_value: Some("dark".into()),
                ..SelectOptions::default()
            },
            SelectSize::Default,
            false,
            true,
        ),
        theme_select(
            SelectOptions {
                disabled: true,
                ..SelectOptions::default()
            },
            SelectSize::Default,
            false,
            false,
        ),
        theme_select(SelectOptions::default(), SelectSize::Default, true, false),
        theme_select(SelectOptions::default(), SelectSize::Sm, false, false),
    ])
}
