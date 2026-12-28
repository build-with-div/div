//! The size of a list item's marker.
//!
//! CSS Lists 3 leaves a symbol's size and its distance from the text to the
//! browser. The numbers here are fitted to pinned Chromium 147: the cases
//! `marker-*` of `tests/fidelity/fixtures/ua-defaults-v1` give every font size
//! from 8px to 32px, and the test in `div-paint/src/list_marker.rs` compares
//! the drawn pixels. How a marker makes its line taller is the group `markers` of
//! `tests/fidelity/fixtures/generated-lists-v1`.

use div_dom::{Document, NodeId};
use div_geometry::LayoutUnit;
use div_style::{
    ComputedStyle, Direction, Display, Float, ListStylePosition, ListStyleType, WhiteSpace,
};
use div_text::{
    used_line_height_metrics, Font, ShapeResult, TextDirection, TextShaper, UsedLineHeightMetrics,
};

use crate::inline::items_builder::style_to_font_description;
use crate::{Fragment, FragmentKind};

/// The side of a disclosure triangle, in ems of the marker's font.
pub const DISCLOSURE_SIDE: f32 = 0.66;

/// How an item's marker looks, and how much of the first line it takes.
pub struct ListMarker {
    pub shape: MarkerShape,
    /// The space from the marker's start edge to the text of an inside marker.
    pub advance: LayoutUnit,
    /// The marker font's rounded ascent and descent.
    pub ascent: f32,
    pub descent: f32,
}

pub enum MarkerShape {
    /// Shaped text with its trailing space, or the `content` of `::marker`.
    Text(ShapeResult),
    /// A disc, circle or square of `size`, `gap` before the text and `top`
    /// below the ascent.
    Symbol { size: f32, gap: f32, top: f32 },
    /// An equilateral triangle on the baseline.
    Disclosure { side: f32, open: bool },
}

/// The width of a text on its line, as other text on lines has it.
fn text_advance(text: &ShapeResult) -> LayoutUnit {
    LayoutUnit::from_f32_ceil(text.width())
}

/// The style a marker is drawn with.
pub fn marker_style(style: &ComputedStyle) -> &ComputedStyle {
    style.marker_style.as_deref().unwrap_or(style)
}

/// The marker of a list item, or `None` when it has none.
pub fn list_marker(doc: &Document, node: NodeId, style: &ComputedStyle) -> Option<ListMarker> {
    if !style.has_list_marker() {
        return None;
    }
    let kind = style.list_style_type;
    let marker = marker_style(style);
    let font: Font = doc.resolve_font(style_to_font_description(marker));
    let metrics = font.font_metrics().copied()?;
    let (ascent, descent) = (metrics.int_ascent(), metrics.int_descent());
    let zoom = doc.zoom() as f32;
    let direction = match style.direction {
        Direction::Ltr => TextDirection::Ltr,
        Direction::Rtl => TextDirection::Rtl,
    };
    let shape_text = |text: &str| TextShaper::new().shape(text, &font, direction);
    let (shape, advance) = match kind {
        _ if style.marker_content().is_some() => {
            let shaped = shape_text(&doc.list_marker_text(node, kind)?);
            let advance = text_advance(&shaped);
            (MarkerShape::Text(shaped), advance)
        }
        ListStyleType::Disc | ListStyleType::Circle | ListStyleType::Square => {
            let size = ((ascent + 1.0) / 3.0).floor();
            let shape = MarkerShape::Symbol {
                size,
                gap: 7.0 + (ascent / 3.0).floor(),
                top: (3.0 * (ascent / 3.0).ceil() / 2.0).floor(),
            };
            let advance = LayoutUnit::from_f32(marker.font_size) + LayoutUnit::from_f32(size + 1.0);
            (shape, advance)
        }
        ListStyleType::DisclosureOpen | ListStyleType::DisclosureClosed => {
            let side = LayoutUnit::from_f32(DISCLOSURE_SIDE * marker.font_size).to_f32();
            // Chromium does not scale the gap with the zoom.
            let gap = 0.4 * marker.font_size / zoom;
            (
                MarkerShape::Disclosure {
                    side,
                    open: kind == ListStyleType::DisclosureOpen,
                },
                LayoutUnit::from_f32(side) + LayoutUnit::from_f32(gap),
            )
        }
        _ => {
            let text = doc.list_marker_text(node, kind)?;
            if text.is_empty() {
                return None;
            }
            let shaped = shape_text(&text);
            let advance = text_advance(&shaped);
            (MarkerShape::Text(shaped), advance)
        }
    };
    Some(ListMarker {
        shape,
        advance,
        ascent,
        descent,
    })
}

/// What an inside marker takes of the item's first line.
#[derive(Clone)]
pub(crate) struct InsideMarker {
    /// From the start of the marker to the text beside it.
    pub(crate) advance: LayoutUnit,
    /// Without the spaces at its end, which hang where a line ends there.
    pub(crate) visible: LayoutUnit,
    pub(crate) end: MarkerEnd,
}

/// What an inside marker ends with, which settles whether a line can end there.
#[derive(Clone)]
pub(crate) enum MarkerEnd {
    /// A shape.
    Box,
    Text(String),
}

/// The inside marker of an item, or `None` for one outside or without marker.
pub(crate) fn inside(doc: &Document, node: NodeId, style: &ComputedStyle) -> Option<InsideMarker> {
    if style.list_style_position != ListStylePosition::Inside {
        return None;
    }
    let ListMarker { shape, advance, .. } = list_marker(doc, node, style)?;
    let MarkerShape::Text(shaped) = &shape else {
        return Some(InsideMarker {
            advance,
            visible: advance,
            end: MarkerEnd::Box,
        });
    };
    let text = doc.list_marker_text(node, style.list_style_type)?;
    let kept = text.trim_end_matches(' ').chars().count();
    let spaces = text_advance(shaped) - LayoutUnit::from_f32_ceil(shaped.width_for_range(0, kept));
    Some(InsideMarker {
        advance,
        visible: advance - spaces,
        end: MarkerEnd::Text(text),
    })
}

/// The ascent and descent that `style`'s font gives a line.
fn strut(doc: &Document, style: &ComputedStyle) -> UsedLineHeightMetrics {
    let font = doc.resolve_font(style_to_font_description(style));
    let metrics = font.font_metrics().copied().unwrap_or_default();
    used_line_height_metrics(&metrics, &style.line_height, style.font_size)
}

/// How far an item's marker reaches over and under the baseline of a line of
/// the item, if it can be more than the item's own font reaches: for a marker
/// in a font of its own.
pub(crate) fn extent(doc: &Document, style: &ComputedStyle) -> Option<(f32, f32)> {
    if !style.has_list_marker() {
        return None;
    }
    let marker = marker_style(style);
    let own_font = marker.font_size != style.font_size
        || marker.line_height != style.line_height
        || marker.font_family != style.font_family
        || marker.font_weight != style.font_weight
        || marker.font_style != style.font_style;
    if !own_font {
        return None;
    }
    Some(reach(doc, style))
}

/// How far an item's marker reaches over and under the baseline.
fn reach(doc: &Document, style: &ComputedStyle) -> (f32, f32) {
    let strut = strut(doc, marker_style(style));
    (strut.ascent, strut.descent)
}

/// The ascent and descent of a line that holds only the item's marker.
pub fn own_line(doc: &Document, style: &ComputedStyle) -> (f32, f32) {
    // It is the item's first line, so `::first-line` styles it.
    let own = strut(doc, style.first_line_style.as_deref().unwrap_or(style));
    match extent(doc, style) {
        Some((ascent, descent)) => (own.ascent.max(ascent), own.descent.max(descent)),
        None => (own.ascent, own.descent),
    }
}

/// The height of a line that holds only the item's marker.
pub fn line_height(doc: &Document, style: &ComputedStyle) -> LayoutUnit {
    let (ascent, descent) = own_line(doc, style);
    LayoutUnit::from_f32(ascent + descent)
}

/// Whether the first content of `node` in the flow is a block, before which an
/// inside marker has a line of its own.
pub(crate) fn starts_with_block(doc: &Document, node: NodeId) -> bool {
    let first = doc.children(node).find_map(|child| {
        let data = doc.node(child);
        let style = &data.style;
        let is_skipped = style.display == Display::None
            || style.float != Float::None
            || style.is_out_of_flow()
            || (matches!(style.white_space, WhiteSpace::Normal | WhiteSpace::Nowrap)
                && (data.text.as_ref()).is_some_and(|text| text.trim().is_empty()));
        if is_skipped {
            None
        } else if style.display == Display::Contents {
            doc.children(child)
                .next()
                .is_some()
                .then(|| starts_with_block(doc, child))
        } else {
            Some(style.display.is_block_level())
        }
    });
    first == Some(true)
}

/// How far an outside marker lowers the first line of `child`, the item's
/// first box in the flow: down to where the marker's top is at the box's top.
pub(crate) fn block_child_shift(
    doc: &Document,
    style: &ComputedStyle,
    child: &Fragment,
) -> LayoutUnit {
    let (ascent, _) = reach(doc, style);
    let shift = first_line(child, doc, 0.0, 0.0).map_or(0.0, |line| ascent - line.baseline);
    LayoutUnit::from_f32(shift.max(0.0))
}

/// Whether one of an item's boxes is or has a line, beside which an outside
/// marker stands.
pub(crate) fn has_line(doc: &Document, children: &[Fragment]) -> bool {
    children.iter().any(|child| {
        child.node_id.is_none() && child.kind == FragmentKind::Box && child.baseline_offset > 0.0
            || first_line(child, doc, 0.0, 0.0).is_some()
    })
}

/// The start of a line, relative to a box around it.
pub struct Line {
    pub left: f32,
    pub right: f32,
    pub baseline: f32,
}

/// The first line of the box `fragment`, in its own or a descendant's block,
/// when that box is at (`left`, `top`).
pub fn first_line(fragment: &Fragment, doc: &Document, left: f32, top: f32) -> Option<Line> {
    for child in &fragment.children {
        if !child.node_id.is_none() {
            let style = &doc.node(child.node_id).style;
            if style.float != Float::None || style.position.is_absolutely_positioned() {
                continue;
            }
        }
        let (x, y) = (
            left + child.offset.left.to_f32(),
            top + child.offset.top.to_f32(),
        );
        if child.node_id.is_none() && child.kind == FragmentKind::Box && child.baseline_offset > 0.0
        {
            let (mut start, mut end) = (f32::INFINITY, f32::NEG_INFINITY);
            for item in &child.children {
                let item_left = item.offset.left.to_f32();
                start = start.min(item_left);
                end = end.max(item_left + item.size.width.to_f32());
            }
            if start > end {
                (start, end) = (0.0, child.size.width.to_f32());
            }
            return Some(Line {
                left: x + start,
                right: x + end,
                baseline: y + child.baseline_offset,
            });
        }
        if let Some(line) = first_line(child, doc, x, y) {
            return Some(line);
        }
    }
    None
}
