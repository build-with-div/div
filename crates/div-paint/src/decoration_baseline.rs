//! The baseline that the decorations of a text follow.
//!
//! An underline runs straight under text that `vertical-align` raises or lowers
//! in the box that has it (CSS Text Decoration 3, section 2.1), so it follows
//! the baseline of that box and not the text's. In Chromium 147 overlines and
//! lines through the text follow the top of the text. The recording is the group `raised`
//! of `tests/fidelity/fixtures/text-details-v1`.

use div_dom::{Document, NodeId};
use div_layout::inline::raised_text::baseline_shift;
use div_layout::{Fragment, TextRunOrientation};
use div_style::{
    ComputedStyle, Display, TextDecoration, TextUnderlinePosition, VerticalAlign, WritingMode,
};
use div_text::{Font, FontMetrics, ShapeResult};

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
    let is_upright = fragment.text_run_orientation == TextRunOrientation::Upright;
    let is_turned = fragment.text_run_orientation == TextRunOrientation::Clockwise;
    let boxes = decorating_boxes(doc, fragment.node_id, style);
    if !is_vertical || !(is_upright || is_turned) {
        return Place {
            origin,
            length: shape.width(),
            across: None,
            moved: None,
            is_upright,
            boxes,
        };
    }
    // The text's box is on whole pixels around its baseline, and the canvas
    // moves to its right side. Around upright glyphs it is not turned yet.
    let ascent = metrics.int_ascent();
    let over = fragment.baseline_offset - ascent;
    let right = left + fragment.size.width.to_f32();
    Place {
        origin: (0.0, ascent),
        length: if is_upright {
            fragment.size.height.to_f32()
        } else {
            shape.width()
        },
        across: Some(ascent + metrics.int_descent()),
        moved: Some(if is_upright {
            ((right - over, top), 90.0)
        } else {
            ((0.0, over), 0.0)
        }),
        is_upright,
        boxes,
    }
}

/// The boxes that the decorations of the text `node` come from, outermost first
/// as the decorations of its `style`.
fn decorating_boxes(doc: &Document, node: NodeId, style: &ComputedStyle) -> Vec<DecoratingBox> {
    let decorations = style.decorations.as_deref().unwrap_or_default();
    // A text without a node has the font of its style.
    let mut boxes: Vec<DecoratingBox> = decorations
        .iter()
        .map(|decoration| DecoratingBox::of(doc, style, decoration))
        .collect();
    let mut left = decorations.len();
    if left == 0 || node.is_none() {
        return boxes;
    }
    let mut drop = Some(0.0);
    let mut around = doc.node(node).parent;
    // The block that has the text's line. The lines of a box around it are as
    // if this block had them.
    let mut block: Option<&ComputedStyle> = None;
    while left > 0 && !around.is_none() {
        let data = doc.node(around);
        if block.is_none() && !matches!(data.style.display, Display::Inline | Display::Contents) {
            block = Some(&data.style);
        }
        if !data.style.text_decoration_line.is_none() && data.style.display != Display::Contents {
            left -= 1;
            boxes[left] = DecoratingBox {
                drop: drop.unwrap_or(0.0),
                ..DecoratingBox::of(doc, block.unwrap_or(&data.style), &decorations[left])
            };
        }
        if data.style.display == Display::Inline
            && data.style.vertical_align != VerticalAlign::Baseline
            && !data.parent.is_none()
        {
            // How far `top` and `bottom` move a text depends on its line.
            let shift = baseline_shift(doc, &data.style, &doc.node(data.parent).style);
            drop = drop.zip(shift).map(|(drop, shift)| drop - shift);
        }
        around = data.parent;
    }
    boxes
}

/// What the lines of a decoration take from the box that has it.
pub(crate) struct DecoratingBox {
    /// How far its baseline is under the text's.
    pub(crate) drop: f32,
    /// The size of its font.
    pub(crate) font_size: f32,
    /// The rounded ascent of its font.
    pub(crate) ascent: f32,
    /// How far its em box reaches under the baseline. Only for `under`.
    pub(crate) em_descent: f32,
}

impl DecoratingBox {
    fn of(doc: &Document, style: &ComputedStyle, decoration: &TextDecoration) -> Self {
        let font = doc.resolve_font(crate::text_painter::style_to_font_description(style));
        let metrics = font.font_metrics().copied().unwrap_or_default();
        let is_under = decoration.underline_position == TextUnderlinePosition::Under;
        Self {
            drop: 0.0,
            font_size: style.font_size,
            ascent: metrics.int_ascent(),
            em_descent: if is_under {
                let em = em_box(&font).unwrap_or((metrics.ascent, metrics.descent));
                em.1 / (em.0 + em.1) * style.font_size
            } else {
                0.0
            },
        }
    }
}

/// How far the em box of `font` reaches over and under the baseline: the
/// typographic ascender and descender of its `OS/2` table.
fn em_box(font: &Font) -> Option<(f32, f32)> {
    let typeface = font.primary_font()?.typeface();
    let table = typeface.copy_table_data(u32::from_be_bytes(*b"OS/2"))?;
    let number = |at: usize| {
        let bytes = table.get(at..at + 2)?.try_into().ok()?;
        Some(f32::from(i16::from_be_bytes(bytes)))
    };
    let (ascender, descender) = (number(68)?, -number(70)?);
    (ascender > 0.0 && descender >= 0.0).then_some((ascender, descender))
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
        let boxes = decorating_boxes(&doc, text, &style);
        boxes.iter().map(|around| around.drop).collect()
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
