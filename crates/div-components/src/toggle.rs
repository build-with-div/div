//! Pressed buttons and groups of pressed buttons.

use div::prelude::*;

use crate::bool_prop::BoolProp;
use crate::css::{black_shadow, set, set_transition, styled};
use crate::primitives::toggle::{ToggleGroupState, ToggleState};
use crate::states::{ring, theme_name, translucent, StateRules, When};
use crate::{current_theme, Orientation};

/// The toggle's surface treatment.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ToggleVariant {
    /// Transparent, with no border.
    #[default]
    Default,
    /// A border around the button.
    Outline,
}

/// The toggle's density.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ToggleSize {
    /// Default height.
    #[default]
    Default,
    /// Compact height.
    Sm,
    /// Large height.
    Lg,
}

#[derive(Clone)]
struct GroupStyle {
    state: ToggleGroupState,
    size: ToggleSize,
    variant: ToggleVariant,
    spacing: u16,
}

fn render(
    button: Element,
    slot: &str,
    variant: ToggleVariant,
    size: ToggleSize,
    joined: Option<bool>,
    children: Vec<ViewNode>,
) -> ViewNode {
    let theme = current_theme();
    let (name, height, padding) = match size {
        ToggleSize::Default => ("default", "36px", "8px"),
        ToggleSize::Sm => ("sm", "32px", "6px"),
        ToggleSize::Lg => ("lg", "40px", "10px"),
    };
    let outline = variant == ToggleVariant::Outline;
    let variant_name = if outline { "outline" } else { "default" };
    button
        .set_attribute("data-variant", variant_name)
        .expect("variant");
    button.set_attribute("data-size", name).expect("size");
    button
        .set_native_appearance(false)
        .expect("authored button");
    button
        .set_attribute("data-slot", slot)
        .expect("toggle slot");
    set(
        &button,
        &[
            ("display", "inline-flex"),
            ("align-items", "center"),
            ("justify-content", "center"),
            ("gap", "8px"),
            ("font-size", "14px"),
            ("line-height", "20px"),
            ("font-weight", "500"),
            ("white-space", "nowrap"),
            ("height", height),
            ("min-width", height),
            ("padding-left", padding),
            ("padding-right", padding),
            ("padding-top", "0px"),
            ("padding-bottom", "0px"),
            ("margin", "0px"),
            ("outline-style", "none"),
            ("box-sizing", "border-box"),
        ],
    );
    set_transition(&button, "color, box-shadow");
    let shadow = if outline && joined.is_none() {
        vec![black_shadow(0.0, 1.0, 2.0, 0.0, 0.05)]
    } else {
        vec![]
    };
    let mut focus = vec![ring(translucent(theme.ring, 0.5))];
    focus.extend(shadow.iter().cloned());
    StateRules::default()
        .rule(&[], |r| {
            ["top", "right", "bottom", "left"]
                .iter()
                .fold(r, |r, side| {
                    r.set(&format!("border-{side}-style"), "solid").set(
                        &format!("border-{side}-width"),
                        if outline { "1" } else { "0" },
                    )
                })
                .set(
                    "border-radius",
                    if joined.is_some() { "0px" } else { "6px" },
                )
                .set("background-color", "transparent")
                .border_color(theme.input)
                .shadow(shadow.clone())
        })
        .rule(&[When::Hover], |r| {
            r.set(
                "background-color",
                if outline { theme.accent } else { theme.muted },
            )
            .set(
                "color",
                if outline {
                    theme.accent_foreground
                } else {
                    theme.muted_foreground
                },
            )
        })
        .rule(&[When::Attribute("data-state", "on")], |r| {
            r.set("background-color", theme.accent)
                .set("color", theme.accent_foreground)
        })
        .rule(&[When::FocusVisible], |r| {
            r.border_color(theme.ring).shadow(focus.clone())
        })
        .rule(&[When::Disabled], |r| {
            r.set("pointer-events", "none").set("opacity", "0.5")
        })
        .apply(
            &button,
            &format!(
                "div-toggle-{variant_name}-{}-{}",
                joined.is_some(),
                theme_name(theme)
            ),
        );
    if let Some(vertical) = joined {
        let (name, sheet) = if vertical {
            ("toggle-joined-vertical", &joined_vertical::SHEET)
        } else {
            ("toggle-joined-horizontal", &joined_horizontal::SHEET)
        };
        crate::states::adopt_once(name, sheet);
    }
    for child in children {
        mount_view(&button, child);
    }
    ViewNode::Element(button)
}

// Group rules select the edges dynamically, including after a child list changes.
div::stylesheet!(joined_horizontal {
    [data-slot="toggle-group"][data-spacing="0"][data-orientation="horizontal"] > [data-slot="toggle-group-item"]:first-child {
        border-top-left-radius: 6px;
        border-bottom-left-radius: 6px;
    }
    [data-slot="toggle-group"][data-spacing="0"][data-orientation="horizontal"] > [data-slot="toggle-group-item"]:last-child {
        border-top-right-radius: 6px;
        border-bottom-right-radius: 6px;
    }
    [data-slot="toggle-group"][data-spacing="0"][data-orientation="horizontal"] > [data-slot="toggle-group-item"] + [data-slot="toggle-group-item"][data-variant="outline"] {
        border-inline-start-width: 0px;
    }
});
div::stylesheet!(joined_vertical {
    [data-slot="toggle-group"][data-spacing="0"][data-orientation="vertical"] > [data-slot="toggle-group-item"]:first-child {
        border-top-left-radius: 6px;
        border-top-right-radius: 6px;
    }
    [data-slot="toggle-group"][data-spacing="0"][data-orientation="vertical"] > [data-slot="toggle-group-item"]:last-child {
        border-bottom-left-radius: 6px;
        border-bottom-right-radius: 6px;
    }
    [data-slot="toggle-group"][data-spacing="0"][data-orientation="vertical"] > [data-slot="toggle-group-item"] + [data-slot="toggle-group-item"][data-variant="outline"] {
        border-top-width: 0px;
    }
});

/// A standalone button that toggles `aria-pressed`. Keep its label stable when pressed.
#[allow(non_snake_case)]
#[component]
pub fn Toggle(
    state: ToggleState,
    #[prop(optional)] variant: ToggleVariant,
    #[prop(optional)] size: ToggleSize,
    #[prop(optional, into)] disabled: BoolProp,
    #[prop(optional, into)] label: String,
    children: Vec<ViewNode>,
) -> ViewNode {
    state.disable_while(disabled);
    let root = state.root();
    if !label.is_empty() {
        crate::landmark_parts::name(&root, &label);
    }
    render(root, "toggle", variant, size, None, children)
}

/// A group of toggles sharing appearance and arrow-key navigation. `spacing` is in 4px units.
/// `disabled` disables every button, as the state's option does.
#[allow(non_snake_case)]
#[component]
pub fn ToggleGroup(
    state: ToggleGroupState,
    #[prop(optional)] variant: ToggleVariant,
    #[prop(optional)] size: ToggleSize,
    #[prop(optional)] spacing: u16,
    #[prop(optional, into)] disabled: BoolProp,
    #[prop(optional, into)] label: String,
    children: Children,
) -> ViewNode {
    state.disable_while(disabled);
    let root = state.root();
    if !label.is_empty() {
        crate::landmark_parts::name(&root, &label);
    }
    styled(
        &root,
        "toggle-group",
        &[
            ("display", "inline-flex"),
            ("align-items", "center"),
            ("gap", &format!("{}px", u32::from(spacing) * 4)),
            ("border-radius", "6px"),
        ],
    );
    if state.orientation() == Orientation::Vertical {
        set(&root, &[("flex-direction", "column")]);
    }
    root.set_attribute("data-spacing", &spacing.to_string())
        .expect("spacing");
    provide_context(GroupStyle {
        state,
        variant,
        size,
        spacing,
    });
    for child in children.build() {
        mount_view(&root, child);
    }
    ViewNode::Element(root)
}

/// A toggle in a [`ToggleGroup`], identified by `value` within the group.
#[allow(non_snake_case)]
#[component]
pub fn ToggleGroupItem(
    #[prop(into)] value: String,
    #[prop(optional, into)] disabled: BoolProp,
    #[prop(optional, into)] label: String,
    children: Vec<ViewNode>,
) -> ViewNode {
    let group = use_context::<GroupStyle>().expect("ToggleGroupItem needs ToggleGroup");
    let item = group.state.item(value, disabled);
    if !label.is_empty() {
        crate::landmark_parts::name(&item, &label);
    }
    item.set_attribute("data-spacing", &group.spacing.to_string())
        .expect("spacing");
    render(
        item,
        "toggle-group-item",
        group.variant,
        group.size,
        (group.spacing == 0).then_some(group.state.orientation() == Orientation::Vertical),
        children,
    )
}
