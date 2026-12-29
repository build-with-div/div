//! Scrolling moves only the contents. The stationary border and shadow
//! stay on the parent backing unless the box has its own reason to group.
//! The overflow painter handles the scroll backing and its clip. Recording
//! another group around the box rounds antialiased border pixels twice.

use super::{allow_transparent_scrolling, opaque_background, scrolls, separates_background, Layer};
use div_dom::Document;
use div_layout::Fragment;
use div_style::ComputedStyle;

#[inline]
pub(super) fn layer(fragment: &Fragment, style: &ComputedStyle, doc: &Document) -> Layer {
    if !scrolls(fragment, style) {
        return Layer::Shared;
    }
    if opaque_background(fragment, style) {
        if separates_background(fragment, style, doc) {
            Layer::TransparentContents
        } else {
            Layer::Opaque
        }
    } else if allow_transparent_scrolling(doc.zoom() * doc.device_scale_factor()) {
        Layer::TransparentContents
    } else {
        Layer::Shared
    }
}
