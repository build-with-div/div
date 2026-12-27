//! Toggle gallery section.
use div::prelude::*;
use div_components::primitives::ToggleState;
use div_components::*;

/// A standalone pressed button.
pub fn section() -> ViewNode {
    // In a row: the panel's column would stretch the toggle.
    crate::row(vec![
        view! { <Toggle state={ToggleState::new(Default::default())} variant={ToggleVariant::Outline}>"Mute"</Toggle> },
    ])
}
