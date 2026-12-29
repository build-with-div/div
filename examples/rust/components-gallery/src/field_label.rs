use super::*;

/// Sibling labels need an explicit target, distinct even in the other theme.
pub(super) fn for_control(text: &'static str, input: &ViewNode) -> ViewNode {
    let ViewNode::Element(control) = input else {
        panic!("a gallery field needs a control");
    };
    let id = control
        .get_attribute("id")
        .unwrap()
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| {
            let id = div_components::primitives::id::unique_id("gallery-field");
            control.set_id(&id).unwrap();
            id
        });
    view! { <Label html_for={id}>{text}</Label> }
}
