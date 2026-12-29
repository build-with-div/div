//! A translucent veil and a stationary panel can share a backing. Painting
//! the veil onto the page first changes the rounding of the shadows. See
//! shadow-white-overlay vs shadow-white-blur in capture_panel_pixels.py.

use super::{Document, Fragment, HashSet, NodeId, PaintCanvas, Visibility};
use div_style::{BlendMode, ComputedStyle, Display};
use skia_safe::canvas::SaveLayerFlags;
use std::cell::Cell;

thread_local! {
    // Only the panel itself inherits this group. Descendant layers still
    // have their own backing, even during a nested paint.
    // Compare identity only. Node IDs can repeat in embedded documents.
    static PANEL: Cell<*const Fragment> = const { Cell::new(std::ptr::null()) };
}

pub(crate) fn includes(fragment: &Fragment) -> bool {
    PANEL.with(|panel| std::ptr::eq(panel.get(), fragment))
}

pub(super) struct Group<'a> {
    canvas: &'a dyn PaintCanvas,
    previous: *const Fragment,
}

impl Drop for Group<'_> {
    fn drop(&mut self) {
        PANEL.with(|panel| panel.set(self.previous));
        self.canvas.restore();
    }
}

pub(super) fn begin<'a>(
    canvas: &'a dyn PaintCanvas,
    doc: &Document,
    panel: &Fragment,
    nodes: &HashSet<NodeId>,
    backdrop: &ComputedStyle,
) -> Option<Group<'a>> {
    let style = &doc.node(panel.node_id).style;
    if backdrop.display == Display::None
        || backdrop.visibility != Visibility::Visible
        || backdrop.background_color.a <= 0.
        || backdrop.background_color.is_opaque()
        || backdrop.opacity != 1.
        || !backdrop.backdrop_filter.is_empty()
        || backdrop.active_opacity_animation
        || style.active_transform_animation
        || style.active_opacity_animation
        || style.will_change_transform
        || style.opacity != 1.
        || style.has_filter()
        || !crate::layer_text::has_outset(style)
        || crate::layer_text::layer(panel, style, doc) != crate::layer_text::Layer::Transparent
        || nodes.iter().any(|&node| {
            let s = &doc.node(node).style;
            !s.backdrop_filter.is_empty() || s.mix_blend_mode != BlendMode::Normal
        })
    {
        return None;
    }
    canvas.save_layer_owned(None, None, SaveLayerFlags::PRESERVE_LCD_TEXT);
    Some(Group {
        canvas,
        previous: PANEL.with(|slot| slot.replace(panel)),
    })
}
