//! Styled accordion parts over the disclosure primitive.

use div::prelude::*;

use crate::bool_prop::BoolProp;
use crate::css::{
    element, inherit_color, set, set_border_color, set_color, set_transition, styled, with_opacity,
};
use crate::icons::{icon_element, Icon};
use crate::primitives::accordion::{AccordionItemState, AccordionState};
use crate::states::{ring, theme_name, StateRules, When};
use crate::theme::look;

fn mount(parent: &Element, children: Vec<ViewNode>) {
    for child in children {
        mount_view(parent, child);
    }
}

/// The accordion root. Supplies state to its items. `disabled` disables
/// every section's button, as the state's option does.
#[allow(non_snake_case)]
#[component]
pub fn Accordion(
    #[prop(builder_default = AccordionState::new(Default::default()))] state: AccordionState,
    #[prop(optional, into)] disabled: BoolProp,
    children: Children,
) -> ViewNode {
    state.disable_while(disabled);
    let root = state.root();
    styled(&root, "accordion", &[]);
    provide_context(state);
    mount(&root, children.build());
    ViewNode::Element(root)
}

/// An accordion section, identified by a unique `value` within the root.
#[allow(non_snake_case)]
#[component]
pub fn AccordionItem(
    #[prop(into)] value: String,
    #[prop(optional, into)] disabled: BoolProp,
    children: Children,
) -> ViewNode {
    let state = use_context::<AccordionState>().expect("AccordionItem needs Accordion");
    let item = state.item(value, disabled);
    let root = item.root();
    let theme = look();
    root.set_attribute("data-slot", "accordion-item")
        .expect("accordion item slot");
    set_border_color(&root, theme.border);
    StateRules::default()
        .rule(&[], |r| {
            r.set("border-bottom-style", "solid")
                .set("border-bottom-width", "1")
        })
        .rule(&[When::LastChild], |r| r.set("border-bottom-width", "0"))
        .apply(&root, "div-accordion-item");
    provide_context(item);
    mount(&root, children.build());
    ViewNode::Element(root)
}

/// The section's heading and disclosure button. Choose a heading `level` for the page outline.
#[allow(non_snake_case)]
#[component]
pub fn AccordionTrigger(
    #[prop(default = 3)] level: u8,
    #[prop(optional, into)] label: String,
    children: Vec<ViewNode>,
) -> ViewNode {
    let state = use_context::<AccordionItemState>().expect("AccordionTrigger needs AccordionItem");
    let theme = look();
    let header = state.header(level);
    set(&header, &[("display", "flex"), ("margin", "0px")]);
    let trigger = state.trigger();
    if !label.is_empty() {
        crate::landmark_parts::name(&trigger, &label);
    }
    styled(
        &trigger,
        "accordion-trigger",
        &[
            ("display", "flex"),
            ("flex-grow", "1"),
            ("flex-shrink", "1"),
            ("flex-basis", "0%"),
            ("align-items", "flex-start"),
            ("justify-content", "space-between"),
            ("gap", "16px"),
            ("padding-top", "16px"),
            ("padding-bottom", "16px"),
            ("font-size", "14px"),
            // `text-sm`: 0.875rem with line-height calc(1.25 / 0.875).
            ("line-height", "calc(1.25 / 0.875)"),
            ("font-weight", "500"),
            ("text-align", "left"),
            ("border-radius", &theme.radius(0.8)),
            ("outline-style", "none"),
            ("background-color", "transparent"),
            ("padding-left", "0px"),
            ("padding-right", "0px"),
        ],
    );
    trigger
        .set_native_appearance(false)
        .expect("authored button");
    set_transition(&trigger, "all");
    inherit_color(&trigger);
    StateRules::default()
        .rule(&[When::Hover], |r| {
            r.set("text-decoration-line", "underline")
        })
        .rule(&[When::FocusVisible], |r| {
            r.border_color(theme.ring)
                .shadow(vec![ring(with_opacity(theme.ring, 50))])
        })
        .rule(&[When::Disabled], |r| {
            r.set("pointer-events", "none").set("opacity", "0.5")
        })
        .apply(
            &trigger,
            &format!("div-accordion-trigger-{}", theme_name(theme)),
        );
    mount(&trigger, children);
    let icon = icon_element(Icon::ChevronDown, 16.0);
    set_color(&icon, "color", theme.muted_foreground);
    set(&icon, &[("pointer-events", "none"), ("flex-shrink", "0")]);
    // `transition-transform duration-200`.
    set_transition(&icon, "transform");
    set(&icon, &[("transition-duration", "200ms")]);
    let weak = icon.downgrade();
    create_effect(move || {
        let transform = if state.is_open() {
            "translateY(2px) rotate(180deg)"
        } else {
            "translateY(2px)"
        };
        if let Some(icon) = weak.upgrade() {
            set(&icon, &[("transform", transform)]);
        }
    });
    trigger.append_child(&icon).expect("attach chevron");
    header.append_child(&trigger).expect("attach trigger");
    ViewNode::Element(header)
}

/// The panel belonging to the section's disclosure button.
#[allow(non_snake_case)]
#[component]
pub fn AccordionContent(children: Vec<ViewNode>) -> ViewNode {
    let state = use_context::<AccordionItemState>().expect("AccordionContent needs AccordionItem");
    let panel = state.content();
    styled(
        &panel,
        "accordion-content",
        &[
            ("overflow", "hidden"),
            ("font-size", "14px"),
            // `text-sm`: 0.875rem with line-height calc(1.25 / 0.875).
            ("line-height", "calc(1.25 / 0.875)"),
        ],
    );
    let padding = element(
        "div",
        "accordion-content-inner",
        &[("padding-bottom", "16px")],
    );
    mount(&padding, children);
    panel.append_child(&padding).expect("attach panel contents");
    ViewNode::Element(panel)
}
