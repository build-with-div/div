//! The size of a list item's marker.
//!
//! CSS Lists 3 leaves a symbol's size and its distance from the text to the
//! browser. The numbers here are fitted to pinned Chromium 147: the cases
//! `marker-*` of `tests/fidelity/fixtures/ua-defaults-v1` give every font size
//! from 8px to 32px, and the test in `div-paint/src/list_marker.rs` compares
//! the drawn pixels. How far a picture is from the text, and how a marker makes
//! its line taller, are the group `markers` of
//! `tests/fidelity/fixtures/generated-lists-v1`.

use div_dom::{
    Document, MarkerContent, MarkerPiece, NodeId, ReplacedContent, ReplacedResourceKind,
};
use div_geometry::LayoutUnit;
use div_style::{
    ComputedStyle, CssImage, Direction, Float, ImageResourceId, ListStylePosition, ListStyleType,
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
    /// Shaped text with its trailing space.
    Text(ShapeResult),
    /// A disc, circle or square of `size`, `gap` before the text and `top`
    /// below the ascent.
    Symbol { size: f32, gap: f32, top: f32 },
    /// An equilateral triangle on the baseline.
    Disclosure { side: f32, open: bool },
    /// The picture of `list-style-image`, on the baseline.
    Image { width: f32, height: f32 },
    /// The `content` of `::marker`: texts and pictures one after another.
    Pieces(Vec<ShapedPiece>),
}

pub enum ShapedPiece {
    Text(ShapeResult),
    /// A picture on the baseline.
    Picture {
        image: ImageResourceId,
        width: f32,
        height: f32,
    },
}

impl ShapedPiece {
    /// The width it takes on its line.
    pub fn width(&self) -> f32 {
        match self {
            Self::Text(text) => text_advance(text).to_f32(),
            Self::Picture { width, .. } => *width,
        }
    }
}

/// The width of a text on its line, as other text on lines has it.
fn text_advance(text: &ShapeResult) -> LayoutUnit {
    LayoutUnit::from_f32_ceil(text.width())
}

/// The space between the picture of `list-style-image` and the text, in device
/// pixels: it does not grow with the scale (the group `scaled`).
pub const IMAGE_GAP: f32 = 7.0;

/// The size of a picture that states only a part of it, or nothing, in a
/// square of `side` (CSS Images 3, section 4.3).
fn picture_size(picture: &ReplacedContent, side: f32, zoom: f32) -> (f32, f32) {
    let width = picture.intrinsic_width.map(|width| width * zoom);
    let height = picture.intrinsic_height.map(|height| height * zoom);
    let ratio = (picture.intrinsic_ratio)
        .filter(|(width, height)| *width > 0.0 && *height > 0.0)
        .map(|(width, height)| width / height);
    match (width, height, ratio) {
        (Some(width), Some(height), _) => (width, height),
        (Some(width), None, ratio) => (width, ratio.map_or(side, |ratio| width / ratio)),
        (None, Some(height), ratio) => (ratio.map_or(side, |ratio| height * ratio), height),
        (None, None, Some(ratio)) if ratio > 1.0 => (side, side / ratio),
        (None, None, Some(ratio)) => (side * ratio, side),
        (None, None, None) => (side, side),
    }
}

fn resource_of(picture: &ReplacedContent) -> Option<ImageResourceId> {
    match picture.resource {
        ReplacedResourceKind::Image(id) | ReplacedResourceKind::StaticSvg(id) => Some(id),
        _ => None,
    }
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
    if style.marker_content().is_some() {
        let pieces = match &doc.node(node).marker {
            Some(MarkerContent::Pieces(pieces)) => pieces
                .iter()
                .filter_map(|piece| match piece {
                    MarkerPiece::Text(text) => Some(ShapedPiece::Text(shape_text(text))),
                    MarkerPiece::Picture(picture) => {
                        let (width, height) = picture_size(picture, 0.0, zoom);
                        Some(ShapedPiece::Picture {
                            image: resource_of(picture)?,
                            width,
                            height,
                        })
                    }
                })
                .collect(),
            _ => vec![ShapedPiece::Text(shape_text(
                &doc.list_marker_text(node, kind)?,
            ))],
        };
        let width = pieces.iter().map(ShapedPiece::width).sum();
        return Some(ListMarker {
            shape: MarkerShape::Pieces(pieces),
            advance: LayoutUnit::from_f32(width),
            ascent,
            descent,
        });
    }
    let side = ascent / 2.0;
    let image = match (&style.list_style_image, &doc.node(node).marker) {
        (Some(CssImage::Raster(_)), Some(MarkerContent::Image(picture))) => {
            Some(picture_size(picture, side, zoom))
        }
        // Without its picture, the item has its bullet or number.
        (Some(CssImage::Raster(_)) | None, _) => None,
        (Some(_), _) => Some((side, side)),
    };
    if let Some((width, height)) = image {
        return Some(ListMarker {
            shape: MarkerShape::Image { width, height },
            advance: LayoutUnit::from_f32(width + IMAGE_GAP),
            ascent,
            descent,
        });
    }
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
    /// A shape or a picture.
    Box,
    Text(String),
}

/// The inside marker of an item, or `None` for one outside or without marker.
pub(crate) fn inside(
    doc: &Document,
    node: NodeId,
    style: &ComputedStyle,
) -> Option<InsideMarker> {
    if style.list_style_position != ListStylePosition::Inside {
        return None;
    }
    let ListMarker { shape, advance, .. } = list_marker(doc, node, style)?;
    let last = match &shape {
        MarkerShape::Text(text) => Some(text),
        MarkerShape::Pieces(pieces) => match pieces.last() {
            Some(ShapedPiece::Text(text)) => Some(text),
            _ => None,
        },
        _ => None,
    };
    let text = last.and_then(|_| match &doc.node(node).marker {
        Some(MarkerContent::Pieces(pieces)) if style.marker_content().is_some() => {
            match pieces.last()? {
                MarkerPiece::Text(text) => Some(text.clone()),
                MarkerPiece::Picture(_) => None,
            }
        }
        _ => doc.list_marker_text(node, style.list_style_type),
    });
    let (Some(shaped), Some(text)) = (last, text) else {
        return Some(InsideMarker {
            advance,
            visible: advance,
            end: MarkerEnd::Box,
        });
    };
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
/// in a font of its own, and with a picture.
pub(crate) fn extent(doc: &Document, node: NodeId, style: &ComputedStyle) -> Option<(f32, f32)> {
    if !style.has_list_marker() {
        return None;
    }
    let marker = marker_style(style);
    let own_font = marker.font_size != style.font_size
        || marker.line_height != style.line_height
        || marker.font_family != style.font_family
        || marker.font_weight != style.font_weight
        || marker.font_style != style.font_style;
    if !own_font && doc.node(node).marker.is_none() && style.list_style_image.is_none() {
        return None;
    }
    reach(doc, node, style)
}

/// How far an item's marker reaches over and under the baseline.
fn reach(doc: &Document, node: NodeId, style: &ComputedStyle) -> Option<(f32, f32)> {
    let mut picture = 0.0_f32;
    match list_marker(doc, node, style)?.shape {
        MarkerShape::Image { height, .. } => picture = height,
        MarkerShape::Pieces(pieces) => {
            for piece in &pieces {
                if let ShapedPiece::Picture { height, .. } = piece {
                    picture = picture.max(*height);
                }
            }
        }
        _ => {}
    }
    let strut = strut(doc, marker_style(style));
    Some((strut.ascent.max(picture), strut.descent))
}

/// The ascent and descent of a line that holds only the item's marker.
pub fn own_line(doc: &Document, node: NodeId, style: &ComputedStyle) -> (f32, f32) {
    let own = strut(doc, style);
    match extent(doc, node, style) {
        Some((ascent, descent)) => (own.ascent.max(ascent), own.descent.max(descent)),
        None => (own.ascent, own.descent),
    }
}

/// The height of a line that holds only the item's marker.
pub fn line_height(doc: &Document, node: NodeId, style: &ComputedStyle) -> LayoutUnit {
    let (ascent, descent) = own_line(doc, node, style);
    LayoutUnit::from_f32(ascent + descent)
}

/// How far an outside marker lowers the first line of `child`, the item's
/// first box in the flow: down to where the marker's top is at the box's top.
pub(crate) fn block_child_shift(
    doc: &Document,
    node: NodeId,
    style: &ComputedStyle,
    child: &Fragment,
) -> LayoutUnit {
    let baseline = || first_line(child, doc, 0.0, 0.0).map(|line| line.baseline);
    let shift = reach(doc, node, style)
        .and_then(|(ascent, _)| Some(ascent - baseline()?))
        .unwrap_or(0.0);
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
