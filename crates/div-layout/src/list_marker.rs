//! The size of a list item's marker.
//!
//! CSS Lists 3 leaves a symbol's size and its distance from the text to the
//! browser. The numbers here are fitted to pinned Chromium 147: the cases
//! `marker-*` of `tests/fidelity/fixtures/ua-defaults-v1` give every font size
//! from 8px to 32px, and the test in `div-paint/src/list_marker.rs` compares
//! the drawn pixels.

use div_dom::{Document, NodeId};
use div_geometry::LayoutUnit;
use div_style::{ComputedStyle, Direction, ListStylePosition, ListStyleType};
use div_text::{Font, ShapeResult, TextDirection, TextShaper};

use crate::inline::items_builder::style_to_font_description;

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
    /// Shaped text with its trailing space.
    Text(ShapeResult),
    /// A disc, circle or square of `size`, `gap` before the text and `top`
    /// below the ascent.
    Symbol { size: f32, gap: f32, top: f32 },
    /// An equilateral triangle on the baseline.
    Disclosure { side: f32, open: bool },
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
    // The `content` of `::marker` is text, whatever the type.
    let kind = match style.marker_content() {
        Some(_) => ListStyleType::None,
        None => style.list_style_type,
    };
    let marker = marker_style(style);
    let font: Font = doc.resolve_font(style_to_font_description(marker));
    let metrics = font.font_metrics().copied()?;
    let (ascent, descent) = (metrics.int_ascent(), metrics.int_descent());
    let zoom = doc.zoom() as f32;
    let (shape, advance) = match kind {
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
            let direction = match style.direction {
                Direction::Ltr => TextDirection::Ltr,
                Direction::Rtl => TextDirection::Rtl,
            };
            let shaped = TextShaper::new().shape(&text, &font, direction);
            let advance = LayoutUnit::from_f32(shaped.width());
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

/// The space an inside marker takes at the start of an item's first line.
pub(crate) fn inside_advance(doc: &Document, node: NodeId, style: &ComputedStyle) -> LayoutUnit {
    if style.list_style_position != ListStylePosition::Inside {
        return LayoutUnit::zero();
    }
    list_marker(doc, node, style).map_or(LayoutUnit::zero(), |marker| marker.advance)
}

/// The height of a line that holds only the marker.
pub fn line_height(doc: &Document, style: &ComputedStyle) -> LayoutUnit {
    let marker = marker_style(style);
    let font = doc.resolve_font(style_to_font_description(marker));
    let metrics = font.font_metrics().copied().unwrap_or_default();
    LayoutUnit::from_f32(div_text::used_line_height(
        &metrics,
        &marker.line_height,
        marker.font_size,
    ))
}
