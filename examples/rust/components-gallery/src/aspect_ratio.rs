//! Aspect ratio gallery section.
use div::prelude::*;
use div_components::*;

/// A 16:9 box with centered content.
pub fn section() -> ViewNode {
    view! { <div style:width="240px">
        <AspectRatio ratio={16.0 / 9.0}>
            <div style:width="100%" style:height="100%" style:display="grid" style:place-items="center" style:background-color="var(--muted)">"16 : 9"</div>
        </AspectRatio>
    </div> }
}
