//! Toggle gallery section.
use div::prelude::*;
use div_components::primitives::ToggleState;
use div_components::*;

/// A standalone pressed button.
pub fn section() -> ViewNode {
    view! { <Toggle state={ToggleState::new(Default::default())} variant={ToggleVariant::Outline}>"Mute"</Toggle> }
}
