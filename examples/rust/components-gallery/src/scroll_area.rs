//! Scroll Area gallery section.
use div::prelude::*;
use div_components::*;

/// A constrained scrollport with more text than it can show.
pub fn section() -> ViewNode {
    view! { <ScrollArea label="Activity" css={&[("width", "180px"), ("height", "80px")]}>
        <div style:height="240px">"Earlier activity"</div>
    </ScrollArea> }
}
