//! Painting of the text, selection and caret of `<input>` and `<textarea>`.
//!
//! Lines, caret and selection boxes come from `div_layout::text_control`; the
//! colors and the paint order are those `text-control-v1` records.

use div_layout::text_control::{
    text_control_editor, text_control_masked, text_control_style, text_control_value, value_editor,
    EditorRect, TextControlEditor,
};

use super::*;

#[path = "text_control_overflow.rs"]
mod text_control_overflow;

fn offset_attribute(doc: &Document, node: NodeId, name: &str) -> Option<usize> {
    doc.attribute(node, name)?.parse().ok()
}

fn canvas_rect(rect: EditorRect, origin: (f32, f32)) -> Rect {
    Rect::from_xywh(
        origin.0 + rect.x,
        origin.1 + rect.y,
        rect.width,
        rect.height,
    )
}

/// A box on whole device pixels, never thinner than one.
pub(super) fn snapped(rect: Rect) -> Rect {
    let (left, top) = (rect.left.round(), rect.top.round());
    Rect::from_ltrb(
        left,
        top,
        rect.right.round().max(left + 1.0),
        rect.bottom.round().max(top + 1.0),
    )
}

fn paint_lines(
    canvas: &Canvas,
    editor: &TextControlEditor,
    origin: (f32, f32),
    visible: (f32, f32),
    style: &ComputedStyle,
) {
    let layout = &editor.layout;
    for line in &layout.lines {
        let top = origin.1 + line.top;
        if top + 2.0 * layout.line_height < visible.0 || top - layout.line_height > visible.1 {
            continue;
        }
        for run in &line.runs {
            if let Some(shape) = &run.shape {
                crate::text_painter::paint_text_tracked(
                    canvas,
                    shape,
                    (origin.0 + run.x, top + layout.baseline),
                    style,
                );
            }
        }
    }
}

fn solid(color: &Color, opacity: f32) -> Paint {
    let mut paint = Paint::default();
    paint.set_style(PaintStyle::Fill);
    paint.set_anti_alias(false);
    set_paint_css_color_with_alpha(&mut paint, color, opacity);
    paint
}

pub(super) fn paint(
    canvas: &Canvas,
    fragment: &Fragment,
    doc: &Document,
    abs_offset: PhysicalOffset,
    opacity_multiplier: f32,
) {
    let node_id = fragment.node_id;
    let node = doc.node(node_id);
    let style = text_control_style(doc, node_id);
    let Some(editor) = value_editor(doc, fragment) else {
        return;
    };
    let focused = doc.attribute(node_id, "data-divui-focused").is_some();
    let value = text_control_value(doc, node_id);
    let placeholder = doc
        .attribute(node_id, "placeholder")
        .filter(|text| value.is_empty() && !text.is_empty());
    if value.is_empty() && placeholder.is_none() && !focused {
        return;
    }
    let (left, top) = (abs_offset.left.to_f32(), abs_offset.top.to_f32());
    let clip = Rect::from_ltrb(
        left + editor.viewport.0,
        top + editor.viewport.1,
        left + editor.viewport.2,
        top + editor.viewport.3,
    );
    // A single line also stays inside the control's own padding box.
    let border = fragment.border;
    let bounds = Rect::from_ltrb(
        left + border.left.to_f32(),
        top + border.top.to_f32(),
        (abs_offset.left + fragment.size.width - border.right).to_f32(),
        (abs_offset.top + fragment.size.height - border.bottom).to_f32(),
    );
    if clip.right <= clip.left || clip.bottom <= clip.top || bounds.right <= bounds.left {
        return;
    }
    let origin = (
        left + editor.origin.0 - node.scroll_left,
        top + editor.origin.1 - node.scroll_top,
    );
    let faded = |style: &ComputedStyle| {
        style.derive(|style| {
            style.color.a *= opacity_multiplier;
            if let div_style::StyleColor::Resolved(color) = &mut style.text_fill_color {
                color.a *= opacity_multiplier;
            }
        })
    };
    canvas.save();
    canvas.clip_rect(bounds, ClipOp::Intersect, false);
    canvas.clip_rect(clip, ClipOp::Intersect, false);

    if let Some(text) = placeholder {
        let shown = match node.style.placeholder_style.as_deref() {
            Some(style) => style.clone(),
            None => style.derive(|style| style.color = Color::from_rgba8(117, 117, 117, 255)),
        };
        // A placeholder has the user's `GrayText`, whatever the page gives it.
        let forced = doc
            .forced_colors
            .filter(|_| shown.forced_color_adjust == div_style::ForcedColorAdjust::Auto);
        let shown = match forced {
            Some(forced) => shown.derive(|style| style.color = forced.gray_text_color()),
            None => shown,
        };
        let normalized;
        let text = if editor.multiline {
            text
        } else {
            normalized = text.replace(['\r', '\n'], "");
            normalized.as_str()
        };
        if let Some(lines) = text_control_editor(doc, fragment, text, &shown, false) {
            let origin = (left + lines.origin.0, top + lines.origin.1);
            text_control_overflow::paint_unselected(
                canvas,
                doc,
                &lines,
                origin,
                (clip.top, clip.bottom),
                &faded(&shown),
                text,
                !focused && text_control_overflow::enabled(&style),
            );
        }
    }

    let anchor = offset_attribute(doc, node_id, "data-divui-selection-anchor").unwrap_or(0);
    let focus = offset_attribute(doc, node_id, "data-divui-selection-focus").unwrap_or(anchor);
    let selection: Vec<Rect> = if focused && anchor != focus {
        editor
            .layout
            .selection_rects(anchor.min(focus), anchor.max(focus))
            .into_iter()
            .map(|rect| snapped(canvas_rect(rect, origin)))
            .collect()
    } else {
        Vec::new()
    };
    let visible = (clip.top, clip.bottom);
    canvas.save();
    for rect in &selection {
        canvas.clip_rect(*rect, ClipOp::Difference, false);
    }
    let ellipsis = !focused && !editor.multiline && text_control_overflow::enabled(&style);
    let value_origin = if ellipsis {
        (left + editor.origin.0, origin.1)
    } else {
        origin
    };
    text_control_overflow::paint_unselected(
        canvas,
        doc,
        &editor,
        value_origin,
        visible,
        &faded(&style),
        value,
        ellipsis,
    );
    canvas.restore();
    // `::selection` rules, or Chromium's own colors; `text-control-selection-v1`.
    let colors = match doc.field_selection() {
        Some((field, colors)) if field == node_id => colors,
        _ => doc.initial_selection_colors(false),
    };
    let selected = style.derive(|style| {
        if let Some(color) = colors.color {
            style.color = color;
            style.text_fill_color = div_style::StyleColor::CurrentColor;
        }
    });
    for rect in &selection {
        canvas.save();
        canvas.clip_rect(*rect, ClipOp::Intersect, false);
        canvas.draw_rect(*rect, &solid(&colors.background, opacity_multiplier));
        paint_lines(
            canvas,
            &editor,
            origin,
            (rect.top, rect.bottom),
            &faded(&selected),
        );
        canvas.restore();
    }

    let hairline = line_width(doc);
    if let (Some(start), Some(end)) = (
        offset_attribute(doc, node_id, "data-divui-composition-start"),
        offset_attribute(doc, node_id, "data-divui-composition-end"),
    ) {
        for rect in editor.layout.composition_rects(start, end) {
            let text = crate::selection_painter::Composed {
                corner: (origin.0, origin.1 + rect.y),
                part: (rect.x, rect.x + rect.width),
                height: rect.height,
                vertical: false,
            };
            crate::selection_painter::paint_composed(
                canvas,
                &text,
                &style,
                hairline,
                opacity_multiplier,
            );
        }
    }
    let editable = doc.attribute(node_id, "readonly").is_none();
    if focused && editable && anchor == focus && !node.text_caret.hidden {
        let caret = editor
            .layout
            .caret_rect(focus, node.text_caret.upstream, hairline);
        let mut paint = Paint::default();
        paint.set_style(PaintStyle::Fill);
        paint.set_anti_alias(false);
        let color = match &style.caret_color {
            Some(color) => color.resolve(&style.color),
            None => style.color,
        };
        set_paint_css_color_with_alpha(&mut paint, &color, opacity_multiplier);
        canvas.draw_rect(snapped(canvas_rect(caret, origin)), &paint);
    }
    canvas.restore();
    debug_assert!(!text_control_masked(doc, node_id) || !editor.multiline);
}
