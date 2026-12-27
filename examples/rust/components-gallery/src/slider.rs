//! Slider gallery section.
use div::prelude::*;
use div_components::primitives::{SliderOptions, SliderState};
use div_components::*;

/// A labeled range with two independently focusable thumbs.
pub fn section() -> ViewNode {
    let state = SliderState::new(SliderOptions {
        default_value: vec![20.0, 70.0],
        ..Default::default()
    });
    view! { <Slider state={state} labels={vec!["Minimum price".into(), "Maximum price".into()]} /> }
}
