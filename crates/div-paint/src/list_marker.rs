//! Painting of list markers with text: numbers and letters.

use div_dom::Document;
use div_geometry::{LayoutUnit, PhysicalOffset};
use div_layout::{Fragment, FragmentKind};
use div_style::{ComputedStyle, CounterStyle, Direction, Float, ListStylePosition};
use div_text::{TextDirection, TextShaper};
use skia_safe::Canvas;

/// How far below `fragment` the baseline of its first line in flow is.
fn first_baseline(fragment: &Fragment, doc: &Document, top: LayoutUnit) -> Option<f32> {
    for child in &fragment.children {
        if !child.node_id.is_none() {
            let style = &doc.node(child.node_id).style;
            if style.float != Float::None || style.position.is_absolutely_positioned() {
                continue;
            }
        }
        let child_top = top + child.offset.top;
        if child.node_id.is_none()
            && child.kind == FragmentKind::Box
            && child.baseline_offset > 0.0
        {
            return Some(child_top.to_f32() + child.baseline_offset);
        }
        if let Some(baseline) = first_baseline(child, doc, child_top) {
            return Some(baseline);
        }
    }
    None
}

/// Paints a marker such as `1. ` so that it ends where the item's box starts,
/// on the baseline of the item's first line.
pub(crate) fn paint_text(
    canvas: &Canvas,
    fragment: &Fragment,
    doc: &Document,
    style: &ComputedStyle,
    offset: PhysicalOffset,
    counter: CounterStyle,
) {
    let marker_style = style.marker_style.as_deref().unwrap_or(style);
    let ordinal = doc.list_item_text(fragment.node_id, counter);
    let right_to_left = style.direction == Direction::Rtl;
    let text = match right_to_left {
        true => format!(" .{ordinal}"),
        false => format!("{ordinal}. "),
    };
    let font = doc.resolve_font(crate::text_painter::style_to_font_description(marker_style));
    let shape = TextShaper::new().shape(&text, &font, TextDirection::Ltr);
    let baseline = first_baseline(fragment, doc, LayoutUnit::zero()).unwrap_or_else(|| {
        let metrics = font.font_metrics().copied().unwrap_or_default();
        let line = div_text::used_line_height_metrics(
            &metrics,
            &marker_style.line_height,
            marker_style.font_size,
        );
        (fragment.border.top + fragment.padding.top).to_f32() + line.ascent
    });
    let (left, width) = (offset.left.to_f32(), fragment.size.width.to_f32());
    let outside = style.list_style_position == ListStylePosition::Outside;
    let x = match (outside, right_to_left) {
        (true, false) => left - shape.width(),
        (true, true) => left + width,
        (false, false) => left + (fragment.border.left + fragment.padding.left).to_f32(),
        (false, true) => {
            let end = (fragment.border.right + fragment.padding.right).to_f32();
            left + width - end - shape.width()
        }
    };
    crate::text_painter::paint_text_tracked(
        canvas,
        &shape,
        (x, offset.top.to_f32() + baseline),
        marker_style,
    );
}
