//! The plain ground behind text while the user's own colours are in use, which
//! keeps it readable on a picture. Chromium lays one rectangle of `Canvas`
//! behind all the text of a block's lines, below what its inline boxes draw
//! (`forced-colors-v1`).

use div_dom::{Document, NodeId};
use div_geometry::PhysicalOffset;
use div_layout::{Fragment, FragmentKind};
use div_style::{Display, Float, ForcedColorAdjust, Visibility};
use skia_safe::{Canvas, Paint, Rect};

use crate::painter::set_paint_css_color;

/// The places of the text in the lines of `block`, whose content starts at
/// `offset`: one for all of them, or one for each run of lines between the
/// blocks among its children. Nothing outside forced colours, nothing for a box without lines of
/// its own, and nothing where the block is hidden or keeps its colours; what an
/// inline box in the lines says about either makes no difference.
pub(crate) fn areas(block: &Fragment, doc: &Document, offset: PhysicalOffset) -> Vec<Rect> {
    if doc.forced_colors.is_none() {
        return Vec::new();
    }
    let mut areas = Vec::new();
    let mut text = Text::default();
    for child in block.children.iter() {
        if is_line(child) {
            for piece in child.children.iter() {
                text.join(doc, piece, at(child, offset));
            }
        } else if ends_lines(child, block, doc) {
            areas.extend(text.area.take());
        }
    }
    areas.extend(text.area);
    let owner = if block.node_id.is_none() {
        text.first.and_then(|text| around_text(doc, text))
    } else {
        Some(block.node_id)
    };
    let has_ground = owner.is_some_and(|owner| {
        let style = &doc.node(owner).style;
        style.visibility == Visibility::Visible
            && style.forced_color_adjust == ForcedColorAdjust::Auto
    });
    if !has_ground {
        areas.clear();
    }
    areas
}

/// Whether `child` is a block among the lines of `block`, so that the lines
/// after it are another formatting context. One inside an inline box, a float
/// and a box out of the flow are not.
fn ends_lines(child: &Fragment, block: &Fragment, doc: &Document) -> bool {
    if child.kind != FragmentKind::Box || child.node_id.is_none() || block.node_id.is_none() {
        return false;
    }
    let data = doc.node(child.node_id);
    if data.style.float != Float::None || data.style.position.is_absolutely_positioned() {
        return false;
    }
    let mut parent = data.parent;
    while !parent.is_none() && doc.node(parent).style.display == Display::Contents {
        parent = doc.node(parent).parent;
    }
    parent == block.node_id
}

/// Lay the ground in `area`.
pub(crate) fn paint(canvas: &Canvas, area: Rect, doc: &Document) {
    let Some(forced) = &doc.forced_colors else {
        return;
    };
    let mut paint = Paint::default();
    paint.set_anti_alias(true);
    set_paint_css_color(&mut paint, &forced.canvas_color());
    canvas.draw_rect(area, &paint);
}

/// A line is a box without an element that holds text or parts of inline
/// boxes. An anonymous block holds lines and answers for them itself.
fn is_line(fragment: &Fragment) -> bool {
    fragment.kind == FragmentKind::Box
        && fragment.node_id.is_none()
        && fragment
            .children
            .iter()
            .any(|child| child.kind == FragmentKind::Text || child.is_inline_box_fragment)
}

fn at(fragment: &Fragment, parent: PhysicalOffset) -> PhysicalOffset {
    PhysicalOffset::new(
        parent.left + fragment.offset.left,
        parent.top + fragment.offset.top,
    )
}

/// The element whose anonymous block holds the text of `node`.
fn around_text(doc: &Document, node: NodeId) -> Option<NodeId> {
    let mut node = doc.node(node).parent;
    while !node.is_none() {
        let data = doc.node(node);
        if !matches!(data.style.display, Display::Inline | Display::Contents) {
            return Some(node);
        }
        node = data.parent;
    }
    None
}

/// The top and height of a text's box, as `getClientRects()` answers it: the
/// font's ascent and descent, each rounded to a whole pixel, around the
/// baseline. The fragment keeps the fractions.
fn text_box(doc: &Document, fragment: &Fragment) -> (f32, f32) {
    let whole = (0.0, fragment.size.height.to_f32());
    let node = [fragment.node_id, fragment.text_style_source]
        .into_iter()
        .find(|node| !node.is_none());
    let style = match node {
        Some(node) => &doc.node(node).style,
        None => match fragment.inherited_style.as_deref() {
            Some(style) => style,
            None => return whole,
        },
    };
    if fragment.kind != FragmentKind::Text || !style.writing_mode.is_horizontal() {
        return whole;
    }
    let font = doc.resolve_font(crate::text_painter::style_to_font_description(style));
    font.font_metrics().map_or(whole, |metrics| {
        let ascent = metrics.int_ascent();
        (
            fragment.baseline_offset - ascent,
            ascent + metrics.int_descent(),
        )
    })
}

#[derive(Default)]
struct Text {
    area: Option<Rect>,
    first: Option<NodeId>,
}

impl Text {
    fn join(&mut self, doc: &Document, fragment: &Fragment, parent: PhysicalOffset) {
        let place = at(fragment, parent);
        if fragment.is_inline_box_fragment {
            for child in fragment.children.iter() {
                self.join(doc, child, place);
            }
            return;
        }
        let (top, height) = text_box(doc, fragment);
        let piece = Rect::from_xywh(
            place.left.to_f32(),
            place.top.to_f32() + top,
            fragment.size.width.to_f32(),
            height,
        );
        if fragment.kind != FragmentKind::Text || piece.is_empty() {
            return;
        }
        self.area = Some(self.area.map_or(piece, |area| Rect::join2(area, piece)));
        let node = [fragment.node_id, fragment.text_style_source]
            .into_iter()
            .find(|node| !node.is_none());
        self.first = self.first.or(node);
    }
}
