//! The baseline that the decorations of a text follow.
//!
//! An underline runs straight under text that `vertical-align` raises or lowers
//! in the box that has it (CSS Text Decoration 3, section 2.1), so it follows
//! the baseline of that box and not the text's. In Chromium 147 overlines and
//! lines through the text follow the text. The recording is the group `raised`
//! of `tests/fidelity/fixtures/text-details-v1`.

use div_dom::{Document, NodeId};
use div_layout::inline::raised_text::baseline_shift;
use div_layout::{Fragment, TextRunOrientation};
use div_style::{ComputedStyle, Display, VerticalAlign, WritingMode};
use div_text::{FontMetrics, ShapeResult};

use crate::applied_decorations::Place;

/// Where the decorations of the text `fragment` go, whose box is at (`left`,
/// `top`) and whose glyphs start at `origin`.
pub(crate) fn place(
    doc: &Document,
    fragment: &Fragment,
    style: &ComputedStyle,
    shape: &ShapeResult,
    metrics: &FontMetrics,
    origin: (f32, f32),
    (left, top): (f32, f32),
) -> Place {
    let is_vertical = matches!(
        style.writing_mode,
        WritingMode::VerticalRl | WritingMode::VerticalLr
    );
    let across = fragment.size.width.to_f32();
    let is_upright = fragment.text_run_orientation == TextRunOrientation::Upright;
    let is_turned = fragment.text_run_orientation == TextRunOrientation::Clockwise;
    let drops = drops(doc, fragment.node_id, style);
    if is_upright {
        // The glyphs stand, but the line runs down beside them.
        Place {
            origin: (0.0, metrics.int_ascent()),
            length: fragment.size.height.to_f32(),
            across: Some(across),
            turned_at: Some((left + across, top)),
            drops: vec![0.0; drops.len()],
        }
    } else {
        Place {
            origin,
            length: shape.width(),
            across: (is_vertical && is_turned).then_some(across),
            turned_at: None,
            drops,
        }
    }
}

/// For each of the decorations that `style` has, outermost first: how far the
/// baseline of its decorating box is under the baseline of the text `node`.
fn drops(doc: &Document, node: NodeId, style: &ComputedStyle) -> Vec<f32> {
    let mut left = style.decorations.as_deref().map_or(0, <[_]>::len);
    let mut drops = vec![0.0; left];
    if left == 0 || node.is_none() {
        return drops;
    }
    let mut drop = 0.0;
    let mut around = doc.node(node).parent;
    while left > 0 && !around.is_none() {
        let data = doc.node(around);
        if !data.style.text_decoration_line.is_none() {
            left -= 1;
            drops[left] = drop;
        }
        if data.style.display == Display::Inline
            && data.style.vertical_align != VerticalAlign::Baseline
            && !data.parent.is_none()
        {
            let Some(shift) = baseline_shift(doc, &data.style, &doc.node(data.parent).style) else {
                break;
            };
            drop -= shift;
        }
        around = data.parent;
    }
    drops
}

#[cfg(test)]
mod tests {
    use div_dom::ElementTag;
    use div_style::TextDecorationLine;

    use super::*;

    /// `inner` in `middle` in `outer`, each with an underline, and a text.
    fn drops_in(middle: VerticalAlign, inner: VerticalAlign) -> Vec<f32> {
        let mut doc = Document::new();
        let mut parent = doc.root();
        let styled = |doc: &mut Document, node: NodeId, parent: Option<NodeId>, align| {
            let mut style = ComputedStyle::initial().derive(|fields| {
                fields.font_size = 20.0;
                fields.vertical_align = align;
                fields.text_decoration_line = TextDecorationLine::UNDERLINE;
                if parent.is_some() {
                    fields.display = Display::Inline;
                }
            });
            let around = parent.map(|parent| doc.node(parent).style.clone());
            div_style::decorations::propagate(
                &mut style,
                around.as_ref().unwrap_or(&ComputedStyle::initial()),
            );
            doc.install_computed_style(node, style);
        };
        styled(&mut doc, parent, None, VerticalAlign::Baseline);
        for align in [middle, inner] {
            let child = doc.create_node(ElementTag::Span);
            doc.append_child(parent, child);
            styled(&mut doc, child, Some(parent), align);
            parent = child;
        }
        let text = doc.create_node(ElementTag::Text);
        doc.append_child(parent, text);
        let style = doc.node(parent).style.clone();
        drops(&doc, text, &style)
    }

    #[test]
    fn each_line_follows_the_box_that_has_it() {
        // The outermost box comes first. `sub` lowers a text by a fifth of the
        // font size and a pixel, so its boxes are higher than it.
        assert_eq!(
            drops_in(VerticalAlign::Sub, VerticalAlign::Length(3.0)),
            [-2.0, 3.0, 0.0]
        );
        assert_eq!(
            drops_in(VerticalAlign::Baseline, VerticalAlign::Length(-4.0)),
            [-4.0, -4.0, 0.0]
        );
        // How far `top` moves a text depends on its line.
        assert_eq!(
            drops_in(VerticalAlign::Length(3.0), VerticalAlign::Top),
            [0.0, 0.0, 0.0]
        );
    }
}
