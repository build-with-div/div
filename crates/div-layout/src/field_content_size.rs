//! CSS Basic User Interface 4: content-based form control sizing.

use div_dom::{Document, FormControlRole, NodeId};
use div_geometry::LayoutUnit;
use div_style::{ComputedStyle, FieldSizing};

use crate::constraint_space::ConstraintSpace;
use crate::layout_context::LayoutDocument;
use crate::text_control::{text_control_masked, text_control_value, EditorLayout, EditorOptions};

/// Intrinsic inline and block sizes of the editor text (or of the placeholder
/// if the value is empty). Supplying an inline size also computes soft wraps.
pub fn measure(
    doc: &Document,
    node: NodeId,
    style: &ComputedStyle,
    role: FormControlRole,
    inline: Option<LayoutUnit>,
) -> (LayoutUnit, LayoutUnit) {
    let value = text_control_value(doc, node);
    let placeholder = value.is_empty();
    let text = if placeholder {
        doc.attribute(node, "placeholder").unwrap_or_default()
    } else {
        value
    };
    let multiline = role == FormControlRole::TextArea;
    let normalized;
    let text = if placeholder && !multiline {
        normalized = text.replace(['\r', '\n'], "");
        normalized.as_str()
    } else {
        text
    };
    let text_style = if placeholder {
        style.placeholder_style.as_deref().unwrap_or(style)
    } else {
        style
    };
    let layout = EditorLayout::new(
        doc,
        text_style,
        text,
        EditorOptions {
            multiline,
            wrap: inline.is_some()
                && !doc
                    .attribute(node, "wrap")
                    .is_some_and(|v| v.eq_ignore_ascii_case("off")),
            masked: !placeholder && text_control_masked(doc, node),
            width: inline.unwrap_or(LayoutUnit::max()).to_f32(),
        },
    );
    let width = if text.is_empty() {
        // The empty field still has room for its insertion caret.
        doc.zoomed(1.0)
    } else {
        layout
            .lines
            .iter()
            .map(|line| line.width)
            .fold(0.0, f32::max)
    };
    (
        LayoutUnit::from_f32_ceil(width),
        LayoutUnit::from_f32(layout.line_height) * layout.lines.len() as i32,
    )
}

/// Recompute the textarea's auto block size after layout determines its
/// content-box inline size, including width constraints and flex/grid sizing.
pub(crate) fn fit_textarea_block(
    doc: &dyn LayoutDocument,
    node: NodeId,
    space: &ConstraintSpace,
    width_specified: bool,
    height_specified: bool,
    min_width: LayoutUnit,
    max_width: LayoutUnit,
    min_height: LayoutUnit,
    max_height: LayoutUnit,
    width: &mut LayoutUnit,
    height: &mut LayoutUnit,
) {
    let data = doc.node(node);
    let style = &data.style;
    if data.form_control != Some(FormControlRole::TextArea)
        || style.field_sizing != FieldSizing::Content
        || style.aspect_ratio.is_some()
    {
        return;
    }
    let (inline, block, min, max) = if style.writing_mode.is_horizontal() {
        if height_specified || crate::containment::physical_height_is_contained(style) {
            return;
        }
        (*width, height, min_height, max_height)
    } else {
        if width_specified || crate::containment::physical_width_is_contained(style) {
            return;
        }
        (*height, width, min_width, max_width)
    };
    let gutter = crate::scrollbars::for_node(space, node)
        .map(|bars| {
            if style.writing_mode.is_horizontal() {
                bars.insets.inline_sum()
            } else {
                bars.insets.block_sum()
            }
        })
        .unwrap_or_default();
    let (_, size) = measure(
        doc.source_document(),
        node,
        style,
        FormControlRole::TextArea,
        Some((inline - gutter).clamp_negative_to_zero()),
    );
    *block = size.clamp(min, max);
}
