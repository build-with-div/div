//! Where the picture of a replaced element is cut off.
//!
//! CSS Overflow 4 gives a replaced element a used `overflow` of `clip` for
//! every value other than `visible` (section 3.1), so `overflow-clip-margin`
//! moves the edge for `hidden` and `auto` too (section 3.2). The scenes `clip`,
//! `margins` and `edges` of `tests/fidelity/fixtures/video-frames-v1` record
//! both for frames of video, and `margins` for a poster too.

use div_dom::ElementTag;
use div_layout::{Fragment, ScrollArea};
use div_style::{ComputedStyle, OverflowClipBox};
use skia_safe::Rect;

/// The box and the length of the `overflow-clip-margin` that an element uses.
/// An `iframe`, an `embed` and an `object` keep a bare `content-box` whatever
/// an author sets (`tests/fidelity/fixtures/replaced-and-textarea-computed-v1`).
pub(crate) fn used_clip_margin(tag: ElementTag, style: &ComputedStyle) -> (OverflowClipBox, f32) {
    if matches!(
        tag,
        ElementTag::IFrame | ElementTag::Embed | ElementTag::Object
    ) {
        return (OverflowClipBox::ContentBox, 0.0);
    }
    (style.overflow_clip_box, style.overflow_clip_margin)
}

/// The box that `overflow-clip-margin` names, around the content box
/// `content`, without the margin's length. It is `content` itself for the
/// value an element starts with.
pub(crate) fn clip_reference_box(
    fragment: &Fragment,
    named: OverflowClipBox,
    content: Rect,
) -> Rect {
    if named == OverflowClipBox::ContentBox {
        return content;
    }
    let padding = ScrollArea::used_padding(fragment);
    let padding_box = Rect::from_ltrb(
        content.left - padding.left.to_f32(),
        content.top - padding.top.to_f32(),
        content.right + padding.right.to_f32(),
        content.bottom + padding.bottom.to_f32(),
    );
    if named == OverflowClipBox::PaddingBox {
        return padding_box;
    }
    let border = ScrollArea::used_border(fragment);
    Rect::from_ltrb(
        padding_box.left - border.left.to_f32(),
        padding_box.top - border.top.to_f32(),
        padding_box.right + border.right.to_f32(),
        padding_box.bottom + border.bottom.to_f32(),
    )
}

/// `area` with `margin` more on every side.
pub(crate) fn with_margin(area: Rect, margin: f32) -> Rect {
    if margin == 0.0 {
        return area;
    }
    area.with_outset((margin, margin))
}

#[cfg(test)]
mod tests {
    use super::*;
    use div_geometry::{BoxStrut, LayoutUnit, PhysicalSize};

    #[test]
    fn an_object_keeps_the_content_box() {
        let mut style = ComputedStyle::default();
        style.update_derived(|style| {
            style.overflow_clip_box = OverflowClipBox::BorderBox;
            style.overflow_clip_margin = 5.0;
        });
        for tag in [ElementTag::Image, ElementTag::Video] {
            let used = used_clip_margin(tag, &style);
            assert_eq!(used, (OverflowClipBox::BorderBox, 5.0));
        }
        for tag in [ElementTag::IFrame, ElementTag::Embed, ElementTag::Object] {
            let used = used_clip_margin(tag, &style);
            assert_eq!(used, (OverflowClipBox::ContentBox, 0.0));
        }
    }

    #[test]
    fn the_box_that_is_named_is_the_reference() {
        let length = LayoutUnit::from_i32;
        let mut fragment = Fragment::new_box(
            div_dom::NodeId::NONE,
            PhysicalSize::new(length(100), length(80)),
        );
        fragment.border = BoxStrut::new(length(1), length(2), length(3), length(4));
        fragment.padding = BoxStrut::new(length(10), length(20), length(30), length(40));
        let content = Rect::from_ltrb(44.0, 11.0, 78.0, 47.0);
        let mut found = Vec::new();
        for named in [
            OverflowClipBox::ContentBox,
            OverflowClipBox::PaddingBox,
            OverflowClipBox::BorderBox,
        ] {
            found.push(clip_reference_box(&fragment, named, content));
        }
        assert_eq!(
            found,
            [
                content,
                Rect::from_ltrb(4.0, 1.0, 98.0, 77.0),
                Rect::from_ltrb(0.0, 0.0, 100.0, 80.0),
            ]
        );
        assert_eq!(
            with_margin(content, 2.5),
            Rect::from_ltrb(41.5, 8.5, 80.5, 49.5)
        );
    }
}
