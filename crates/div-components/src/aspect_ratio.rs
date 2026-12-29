//! A box that sizes its content to a preferred width-to-height ratio.

use div::prelude::*;

use crate::css::element;
use crate::landmark_parts::mount;

/// Hold `children` in a box with the given width-to-height `ratio` (default 1:1).
/// Nonpositive or nonfinite ratios fall back to 1:1.
#[allow(non_snake_case)]
#[component]
pub fn AspectRatio(
    #[prop(default = 1.0)] ratio: f64,
    #[prop(builder_default = Vec::new())] children: Vec<ViewNode>,
) -> ViewNode {
    let ratio = if ratio.is_finite() && ratio > 0.0 {
        ratio
    } else {
        1.0
    };
    let root = element(
        "div",
        "aspect-ratio",
        &[
            ("position", "relative"),
            ("width", "100%"),
            ("aspect-ratio", &ratio.to_string()),
        ],
    );
    let inner = element(
        "div",
        "aspect-ratio-content",
        &[
            ("position", "absolute"),
            ("top", "0px"),
            ("right", "0px"),
            ("bottom", "0px"),
            ("left", "0px"),
        ],
    );
    let inner = mount(inner, children);
    mount(root, vec![inner])
}
