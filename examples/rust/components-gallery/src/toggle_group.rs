//! Toggle Group gallery section.
use div::prelude::*;
use div_components::primitives::{ToggleGroupOptions, ToggleGroupState};
use div_components::*;

/// A group for text formatting.
pub fn section() -> ViewNode {
    let state = ToggleGroupState::new(ToggleGroupOptions {
        multiple: true,
        ..Default::default()
    });
    view! { <ToggleGroup state={state} variant={ToggleVariant::Outline}>
        <ToggleGroupItem value="bold">"Bold"</ToggleGroupItem>
        <ToggleGroupItem value="italic">"Italic"</ToggleGroupItem>
    </ToggleGroup> }
}
