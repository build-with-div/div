//! Pressed buttons and groups of pressed buttons.

use div::prelude::*;

use crate::bool_prop::BoolProp;
use crate::css::{black_shadow, inherit_color, set, set_transition, styled, with_opacity};
use crate::primitives::toggle::{ToggleGroupState, ToggleState};
use crate::states::{ring, theme_name, StateRules, Target, When};
use crate::theme::look;
use crate::Orientation;

/// The toggle's surface treatment.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ToggleVariant {
    /// Transparent, with no border.
    #[default]
    Default,
    /// A border around the button.
    Outline,
}

impl ToggleVariant {
    fn name(self) -> &'static str {
        match self {
            Self::Default => "default",
            Self::Outline => "outline",
        }
    }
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

impl ToggleSize {
    fn name(self) -> &'static str {
        match self {
            Self::Default => "default",
            Self::Sm => "sm",
            Self::Lg => "lg",
        }
    }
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
    let theme = look();
    let (height, padding) = match size {
        ToggleSize::Default => ("36px", "8px"),
        ToggleSize::Sm => ("32px", "6px"),
        ToggleSize::Lg => ("40px", "10px"),
    };
    // A group's item is `w-auto min-w-0 shrink-0 px-3`.
    let grouped = slot == "toggle-group-item";
    let padding = if grouped { "12px" } else { padding };
    let outline = variant == ToggleVariant::Outline;
    let variant_name = variant.name();
    button
        .set_attribute("data-variant", variant_name)
        .expect("variant");
    button
        .set_attribute("data-size", size.name())
        .expect("size");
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
            ("line-height", "calc(1.25 / 0.875)"),
            ("font-weight", "500"),
            ("white-space", "nowrap"),
            ("height", height),
            ("min-width", if grouped { "0px" } else { height }),
            ("padding-left", padding),
            ("padding-right", padding),
            ("padding-top", "0px"),
            ("padding-bottom", "0px"),
            ("margin", "0px"),
            ("outline-style", "none"),
            ("box-sizing", "border-box"),
        ],
    );
    inherit_color(&button);
    set_transition(&button, "color, box-shadow");
    let shadow = if outline && joined.is_none() {
        vec![black_shadow(0.0, 1.0, 2.0, 0.0, 0.05)]
    } else {
        vec![]
    };
    let ringed = |color: String| {
        let mut layers = vec![ring(color)];
        layers.extend(shadow.iter().cloned());
        layers
    };
    let invalid = When::Attribute("aria-invalid", "true");
    // `rounded-md`, or `data-[spacing=0]:rounded-none` in a group.
    let radius = if joined.is_some() {
        "0px".to_owned()
    } else {
        theme.radius(0.8)
    };
    if grouped {
        set(&button, &[("flex-shrink", "0")]);
        StateRules::default()
            .rule(&[When::Focus], |r| r.set("z-index", "10"))
            .apply(&button, "div-toggle-group-item");
    }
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
                .set("border-radius", radius)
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
        .rule(&[When::FocusVisible], |r| {
            r.border_color(theme.ring)
                .shadow(ringed(with_opacity(theme.ring, 50)))
        })
        .rule(&[When::Disabled], |r| {
            r.set("pointer-events", "none").set("opacity", "0.5")
        })
        .rule(&[invalid], |r| r.border_color(theme.destructive))
        .rule(&[When::Attribute("data-state", "on")], |r| {
            r.set("background-color", theme.accent)
                .set("color", theme.accent_foreground)
        })
        .rule(&[invalid, When::FocusVisible], |r| {
            r.shadow(ringed(with_opacity(theme.destructive, 20)))
        })
        .rule(&[When::Dark, invalid, When::FocusVisible], |r| {
            r.shadow(ringed(with_opacity(theme.destructive, 40)))
        })
        // The icons inside.
        .rule_on(Target::Descendant("svg"), &[], |r| {
            r.set("pointer-events", "none").set("flex-shrink", "0")
        })
        .rule_on(Target::UnsizedIcon, &[], |r| {
            r.set("width", "16px").set("height", "16px")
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
        border-top-left-radius: var(--toggle-group-radius);
        border-bottom-left-radius: var(--toggle-group-radius);
    }
    [data-slot="toggle-group"][data-spacing="0"][data-orientation="horizontal"] > [data-slot="toggle-group-item"]:last-child {
        border-top-right-radius: var(--toggle-group-radius);
        border-bottom-right-radius: var(--toggle-group-radius);
    }
    [data-slot="toggle-group"][data-spacing="0"][data-orientation="horizontal"] > [data-slot="toggle-group-item"] + [data-slot="toggle-group-item"][data-variant="outline"] {
        border-inline-start-width: 0px;
    }
});
div::stylesheet!(joined_vertical {
    [data-slot="toggle-group"][data-spacing="0"][data-orientation="vertical"] > [data-slot="toggle-group-item"]:first-child {
        border-top-left-radius: var(--toggle-group-radius);
        border-top-right-radius: var(--toggle-group-radius);
    }
    [data-slot="toggle-group"][data-spacing="0"][data-orientation="vertical"] > [data-slot="toggle-group-item"]:last-child {
        border-bottom-left-radius: var(--toggle-group-radius);
        border-bottom-right-radius: var(--toggle-group-radius);
    }
    [data-slot="toggle-group"][data-spacing="0"][data-orientation="vertical"] > [data-slot="toggle-group-item"] + [data-slot="toggle-group-item"][data-variant="outline"] {
        border-top-width: 0px;
    }
});

/// A standalone button that toggles `aria-pressed`. Keep its label stable when pressed.
#[allow(non_snake_case)]
#[component]
pub fn Toggle(
    #[prop(builder_default = ToggleState::new(Default::default()))] state: ToggleState,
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
    #[prop(builder_default = ToggleGroupState::new(Default::default()))] state: ToggleGroupState,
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
    // `rounded-md`: calc(var(--radius) * 0.8).
    let radius = look().radius(0.8);
    styled(
        &root,
        "toggle-group",
        &[
            // `flex w-fit`.
            ("display", "flex"),
            ("width", "fit-content"),
            ("align-items", "center"),
            ("gap", &format!("{}px", u32::from(spacing) * 4)),
            ("border-radius", &radius),
        ],
    );
    root.set_style("--toggle-group-radius", &radius)
        .expect("the joined corners");
    for (name, value) in [("data-variant", variant.name()), ("data-size", size.name())] {
        root.set_attribute(name, value)
            .unwrap_or_else(|error| panic!("set {name}: {error}"));
    }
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
