//! Collapsible gallery section.
use div::prelude::*;
use div_components::primitives::CollapsibleState;
use div_components::*;

/// One disclosure with arbitrary content.
pub fn section() -> ViewNode {
    view! { <Collapsible state={CollapsibleState::new(Default::default())}>
        <CollapsibleTrigger>"Release details"</CollapsibleTrigger>
        <CollapsibleContent><p>"Includes the desktop and headless builds."</p></CollapsibleContent>
    </Collapsible> }
}
