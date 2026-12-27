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
use div_geometry::{BoxStrut, LayoutUnit, PhysicalOffset};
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
        let (left, top, right, bottom) = snapped_box(fragment, offset, area);
        if !both {
            return Self::Rect(if x {
                Rect::new(left, top - OPEN, right - left, bottom - top + 2.0 * OPEN)
            } else {
                Rect::new(left - OPEN, top, right - left + 2.0 * OPEN, bottom - top)
            });
        }
        let margin = style.overflow_clip_margin.max(0.0);
        let rect = SkRect::from_ltrb(left - margin, top - margin, right + margin, bottom + margin);
        if crate::painter::has_overflow_border_radius(fragment, style) {
            let rounded =
                crate::painter::build_clip_rrect(&rect, fragment, style, area, margin, margin);
            return Self::Rounded(rounded);
        }
        Self::Rect(Rect::new(rect.left, rect.top, rect.width(), rect.height()))
    }

    pub fn apply(&self, canvas: &Canvas) {
        match self {
            Self::None => {}
            Self::Rect(rect) => clip_viewport(canvas, *rect, false),
            Self::Rounded(rounded) => {
                canvas.clip_rrect(rounded, ClipOp::Intersect, true);
            }
        }
    }

    pub fn contains(&self, point: Point) -> bool {
        match self {
            Self::None => true,
            Self::Rect(rect) => super::hit::contains(*rect, point),
            Self::Rounded(rounded) => {
                // As small a square as keeps its size at any place on a page.
                let side = 1.0 / 64.0;
                rounded.contains(SkRect::from_xywh(point.x, point.y, side, side))
            }
        }
    }
}

/// One of the boxes of `fragment` at `offset`, its edges on whole pixels.
fn snapped_box(
    fragment: &Fragment,
    offset: PhysicalOffset,
    area: OverflowClipBox,
) -> (f32, f32, f32, f32) {
    let border = ScrollArea::used_border(fragment);
    let padding = ScrollArea::used_padding(fragment);
    let zero = BoxStrut::zero();
    let (border, padding) = match area {
        OverflowClipBox::BorderBox => (zero, zero),
        OverflowClipBox::PaddingBox => (border, zero),
        OverflowClipBox::ContentBox => (border, padding),
    };
    let edge = |place: LayoutUnit| place.round_i32() as f32;
    (
        edge(offset.left + border.left + padding.left),
        edge(offset.top + border.top + padding.top),
        edge(offset.left + fragment.size.width - border.right - padding.right),
        edge(offset.top + fragment.size.height - border.bottom - padding.bottom),
    )
}
