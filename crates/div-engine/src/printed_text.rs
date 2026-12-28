//! The text that a printed page shows.

use div_dom::{Document, NodeId};
use div_layout::{Fragment, FragmentKind};
use div_style::Visibility;

/// A rectangle in device pixels: left, top, width, height.
pub(crate) type Place = [f64; 4];

/// The text a fragment tree shows, with each piece's place from the tree's
/// top left corner. Not there is what `visibility` or `opacity: 0` hides, and
/// a piece that a box around it cuts off as a whole.
pub(crate) fn texts(document: &Document, tree: &Fragment) -> Vec<(String, Place)> {
    let mut texts = Vec::new();
    let everywhere = [
        f64::NEG_INFINITY,
        f64::NEG_INFINITY,
        f64::INFINITY,
        f64::INFINITY,
    ];
    collect(document, tree, (0.0, 0.0), everywhere, &mut texts);
    texts
}

/// `shown` is what the boxes around the fragment leave of the plane: left,
/// top, right, bottom.
fn collect(
    document: &Document,
    fragment: &Fragment,
    (left, top): (f64, f64),
    mut shown: [f64; 4],
    texts: &mut Vec<(String, Place)>,
) {
    let left = left + fragment.offset.left.to_f64();
    let top = top + fragment.offset.top.to_f64();
    let right = left + fragment.size.width.to_f64();
    let bottom = top + fragment.size.height.to_f64();
    if fragment.kind == FragmentKind::Text {
        let text = fragment.text_content.as_deref().unwrap_or_default();
        let is_in = left < shown[2] && right > shown[0] && top < shown[3] && bottom > shown[1];
        if is_in && !text.trim().is_empty() && is_visible(document, fragment.node_id) {
            texts.push((text.to_owned(), [left, top, right - left, bottom - top]));
        }
    } else if !fragment.node_id.is_none()
        && document.node(fragment.node_id).style.opacity <= 0.0
    {
        return;
    }
    if fragment.has_overflow_clip && fragment.kind != FragmentKind::Viewport {
        let border = &fragment.border;
        let inside = [
            left + border.left.to_f64(),
            top + border.top.to_f64(),
            right - border.right.to_f64(),
            bottom - border.bottom.to_f64(),
        ];
        let both = !fragment.inline_axis_clip_only;
        shown[0] = shown[0].max(inside[0]);
        shown[2] = shown[2].min(inside[2]);
        if both {
            shown[1] = shown[1].max(inside[1]);
            shown[3] = shown[3].min(inside[3]);
        }
    }
    for child in &fragment.children {
        collect(document, child, (left, top), shown, texts);
    }
}

/// Whether the element around a text is visible.
fn is_visible(document: &Document, text: NodeId) -> bool {
    if text.is_none() {
        return true;
    }
    let parent = document.node(text).parent;
    parent.is_none() || document.node(parent).style.visibility == Visibility::Visible
}
