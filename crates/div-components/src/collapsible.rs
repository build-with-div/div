//! A button that reveals an arbitrary panel without imposing a visual style.

use div::prelude::*;

use crate::bool_prop::BoolProp;
use crate::css::styled;
use crate::primitives::collapsible::CollapsibleState;

fn part(element: Element, slot: &str, children: Vec<ViewNode>) -> ViewNode {
    styled(&element, slot, &[]);
    for child in children {
        mount_view(&element, child);
    }
    ViewNode::Element(element)
}

/// The disclosure root. Supplies state to the trigger and panel. `disabled`
/// disables the trigger, as the state's option does.
#[allow(non_snake_case)]
#[component]
pub fn Collapsible(
    #[prop(builder_default = CollapsibleState::new(Default::default()))] state: CollapsibleState,
    #[prop(optional, into)] disabled: BoolProp,
    children: Children,
) -> ViewNode {
    state.disable_while(disabled);
    let root = state.root();
    provide_context(state);
    part(root, "collapsible", children.build())
}

/// The native button that toggles the disclosure.
#[allow(non_snake_case)]
#[component]
pub fn CollapsibleTrigger(
    #[prop(optional, into)] label: String,
    children: Vec<ViewNode>,
) -> ViewNode {
    let state = use_context::<CollapsibleState>().expect("CollapsibleTrigger needs Collapsible");
    let trigger = state.trigger();
    if !label.is_empty() {
        crate::landmark_parts::name(&trigger, &label);
    }
    part(trigger, "collapsible-trigger", children)
}

/// The disclosure panel. Its children remain mounted when hidden.
#[allow(non_snake_case)]
#[component]
pub fn CollapsibleContent(children: Vec<ViewNode>) -> ViewNode {
    let state = use_context::<CollapsibleState>().expect("CollapsibleContent needs Collapsible");
    part(state.content(), "collapsible-content", children)
}
