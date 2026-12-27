//! The plain ground behind text while the user's own colours are in use, which
//! keeps it readable on a picture. Chromium lays one rectangle of `Canvas`
//! behind all the text of a block's lines, below what its inline boxes draw
//! (`forced-colors-v1`).

use div_dom::Document;
use div_geometry::PhysicalOffset;
use div_layout::{Fragment, FragmentKind};
use div_style::{ComputedStyle, ForcedColorAdjust, Visibility};
use skia_safe::{Canvas, Paint, Rect};

use crate::painter::set_paint_css_color;

/// Paint the ground for the text directly in `block`, whose content starts at
/// `offset`.
pub(crate) fn paint(canvas: &Canvas, block: &Fragment, doc: &Document, offset: PhysicalOffset) {
    let Some(forced) = &doc.forced_colors else {
        return;
    };
    if block.is_inline_box_fragment {
        return;
    }
    let mut area = None;
    for child in block.children.iter() {
        join_text(child, doc, offset, &mut area);
    }
    let Some(area) = area else {
        return;
    };
    let mut paint = Paint::default();
    paint.set_anti_alias(false);
    set_paint_css_color(&mut paint, &forced.canvas_color());
    // Whole pixels, so that no edge of the picture shines through.
    let ground = Rect::from_ltrb(
        area.left.floor(),
        area.top.floor(),
        area.right.ceil(),
        area.bottom.ceil(),
    );
    canvas.draw_rect(ground, &paint);
}

fn join_text(
    fragment: &Fragment,
    doc: &Document,
    parent: PhysicalOffset,
    area: &mut Option<Rect>,
) {
    let left = parent.left + fragment.offset.left;
    let top = parent.top + fragment.offset.top;
    if fragment.is_inline_box_fragment {
        for child in fragment.children.iter() {
            join_text(child, doc, PhysicalOffset::new(left, top), area);
        }
        return;
    }
    if fragment.kind != FragmentKind::Text || !text_style(fragment, doc).is_some_and(has_ground) {
        return;
    }
    let text = Rect::from_xywh(
        left.to_f32(),
        top.to_f32(),
        fragment.size.width.to_f32(),
        fragment.size.height.to_f32(),
    );
    if !text.is_empty() {
        *area = Some(area.map_or(text, |area| Rect::join2(area, text)));
    }
}

fn text_style<'a>(fragment: &'a Fragment, doc: &'a Document) -> Option<&'a ComputedStyle> {
    if !fragment.node_id.is_none() {
        Some(&doc.node(fragment.node_id).style)
    } else if !fragment.text_style_source.is_none() {
        Some(&doc.node(fragment.text_style_source).style)
    } else {
        fragment.inherited_style.as_deref()
    }
}

fn has_ground(style: &ComputedStyle) -> bool {
    style.visibility == Visibility::Visible && style.forced_color_adjust == ForcedColorAdjust::Auto
}
