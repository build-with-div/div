//! Aspect ratio gallery section.
use div::prelude::*;
use div_components::*;

/// A 16:9 box with centered content.
pub fn section() -> ViewNode {
    // `bg-muted`: the theme's token (Div has no `--muted` custom property).
    let muted = div_components::current_theme().muted.css();
    view! { <div style:width="240px">
        <AspectRatio ratio={16.0 / 9.0}>
            <div style:width="100%" style:height="100%" style:display="grid" style:place-items="center" style:background-color={muted}>"16 : 9"</div>
        </AspectRatio>
    </div> }
}
