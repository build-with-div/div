//! What an outer `svg` clips its content to (CSS Overflow 3, sections 3.1 and
//! 3.2; CSS Contain 2, section 3.3).
//!
//! `svg-viewport-v1` records what Chromium draws and hits. As in the
//! specifications an `svg` has no scrollport: every `overflow` but `visible`
//! is `clip`, and paint containment clips both axes. When both are clipped,
//! the edge is the box that `overflow-clip-margin` names, moved out by its
//! length and rounded with the box's corners. When one is clipped, the edge is
//! the padding box, without that margin and without rounded corners.

use div_dom::Document;
use div_geometry::{LayoutUnit, PhysicalOffset};
use div_layout::{Fragment, ScrollArea};
use div_style::{ComputedStyle, OverflowClipBox};
use div_svg::paint::clip_viewport;
use div_svg::{Point, Rect};
use skia_safe::{ClipOp, RRect, Rect as SkRect};

use super::Canvas;

/// How far an axis without a clip reaches beyond the box, in layout pixels.
const OPEN: f32 = 1_000_000.0;

/// The clip of an outer `svg`'s content, in layout pixels.
pub(super) enum OuterClip {
    None,
    Rect(Rect),
    Rounded(RRect),
}

impl OuterClip {
    pub fn of(
        doc: &Document,
        style: &ComputedStyle,
        fragment: &Fragment,
        offset: PhysicalOffset,
    ) -> Self {
        let (x, y) = crate::painter::paint_overflow_clip_axes(fragment, style, doc);
        if !x && !y {
            return Self::None;
        }
        let both = x && y;
        let area = if both {
            style.overflow_clip_box
        } else {
            OverflowClipBox::PaddingBox
        };
        let margin = if both {
            style.overflow_clip_margin.max(0.0)
        } else {
            0.0
        };
        let rounded = both && crate::painter::has_overflow_border_radius(fragment, style);
        // Chromium measures the clip of paint containment and a rounded one
        // from whole pixels, and leaves the rounded one between pixels.
        let from_pixels = rounded || style.has_paint_containment();
        let edges = clip_box(fragment, offset, area, margin, from_pixels);
        if rounded {
            let [left, top, right, bottom] = edges;
            let rect = SkRect::from_ltrb(left, top, right, bottom);
            return Self::Rounded(crate::painter::build_clip_rrect(
                &rect, fragment, style, area, margin, margin,
            ));
        }
        let [left, top, right, bottom] = edges.map(|edge| (edge + 0.5).floor());
        let (width, height) = (right - left, bottom - top);
        Self::Rect(match (x, y) {
            (true, true) => Rect::new(left, top, width, height),
            (true, false) => Rect::new(left, top - OPEN, width, height + 2.0 * OPEN),
            _ => Rect::new(left - OPEN, top, width + 2.0 * OPEN, height),
        })
    }

    pub fn apply(&self, canvas: &Canvas) {
        match self {
            Self::None => {}
            Self::Rect(rect) => {
                // Only a turned edge crosses pixels.
                let turned = !canvas.local_to_device_as_3x3().rect_stays_rect();
                clip_viewport(canvas, *rect, turned);
            }
            Self::Rounded(rounded) => {
                canvas.clip_rrect(rounded, ClipOp::Intersect, true);
            }
        }
    }

    pub fn contains(&self, point: Point) -> bool {
        match self {
            Self::None => true,
            Self::Rect(rect) => super::hit::contains(*rect, point),
            Self::Rounded(rounded) => holds(rounded, point),
        }
    }
}

/// The left, top, right and bottom edge of one of the boxes of `fragment` at
/// `offset`, moved out by `margin`. The padding box is put on whole pixels
/// first when `from_pixels` is set.
fn clip_box(
    fragment: &Fragment,
    offset: PhysicalOffset,
    area: OverflowClipBox,
    margin: f32,
    from_pixels: bool,
) -> [f32; 4] {
    let border = ScrollArea::used_border(fragment);
    let padding = ScrollArea::used_padding(fragment);
    let edge = |place: LayoutUnit| {
        if from_pixels {
            place.round_i32() as f32
        } else {
            place.to_f32()
        }
    };
    let out = |border: LayoutUnit, padding: LayoutUnit| {
        margin
            + match area {
                OverflowClipBox::BorderBox => border.to_f32(),
                OverflowClipBox::PaddingBox => 0.0,
                OverflowClipBox::ContentBox => -padding.to_f32(),
            }
    };
    let (right, bottom) = (
        offset.left + fragment.size.width - border.right,
        offset.top + fragment.size.height - border.bottom,
    );
    [
        edge(offset.left + border.left) - out(border.left, padding.left),
        edge(offset.top + border.top) - out(border.top, padding.top),
        edge(right) + out(border.right, padding.right),
        edge(bottom) + out(border.bottom, padding.bottom),
    ]
}

/// Whether a point is in the border box of `fragment` with its corners
/// rounded.
pub(super) fn in_rounded_box(
    style: &ComputedStyle,
    fragment: &Fragment,
    offset: PhysicalOffset,
    point: Point,
) -> bool {
    if !crate::painter::has_overflow_border_radius(fragment, style) {
        return true;
    }
    let [left, top, right, bottom] =
        clip_box(fragment, offset, OverflowClipBox::BorderBox, 0.0, false);
    let rect = SkRect::from_ltrb(left, top, right, bottom);
    let rounded = crate::painter::build_clip_rrect(
        &rect,
        fragment,
        style,
        OverflowClipBox::BorderBox,
        0.0,
        0.0,
    );
    holds(&rounded, point)
}

fn holds(rounded: &RRect, point: Point) -> bool {
    // As small a square as keeps its size at any place on a page.
    let side = 1.0 / 64.0;
    rounded.contains(SkRect::from_xywh(point.x, point.y, side, side))
}
