//! Geometry of the controls the browser draws (`div_dom::BrowserControl`).
//!
//! CSS leaves a control's inside to the browser. The numbers are measured
//! from pinned Chromium 147: the cases `look-*` of
//! `tests/fidelity/fixtures/ua-defaults-v1`.

use div_dom::{Document, ElementTag, FormControlRole, NodeId};
use div_geometry::LayoutUnit;
use div_style::ComputedStyle;

use crate::inline::items_builder::style_to_font_description;
use crate::layout_context::LayoutDocument;
use crate::Fragment;

/// The space beside a drop-down's text, before it and after it (for the
/// arrow), and above and below it, in CSS pixels.
pub const DROP_DOWN_SPACE: (f32, f32, f32) = (4.0, 16.0, 1.0);

/// Ascent and height of one line of a control's label.
pub fn label_line(doc: &Document, style: &ComputedStyle) -> (f32, f32) {
    let font = doc.resolve_font(style_to_font_description(style));
    let metrics = font.font_metrics().copied().unwrap_or_default();
    let line = div_text::used_line_height_metrics(&metrics, &style.line_height, style.font_size);
    (line.ascent, line.ascent + line.descent)
}

/// The style of a file field's button. Chromium gives
/// `::file-selector-button` the controls' family, Arial, at the field's size
/// and with a normal line height, whatever family the field has
/// (`native-control-boxes-v1`, case `input_file`).
pub fn file_button_style(style: &ComputedStyle) -> ComputedStyle {
    style.derive(|button| {
        button.font_family = div_style::FontFamilyList::single("Arial");
        button.line_height = div_style::LineHeight::Normal;
    })
}

/// The space between a file field's button text and the button's edge,
/// across and down: a 2px border in whole device pixels, rounded down, and
/// padding of 6px across and 1px down as it is.
pub fn file_button_space(doc: &Document) -> (f32, f32) {
    let border = doc.zoomed(2.0).floor();
    (border + doc.zoomed(6.0), border + doc.zoomed(1.0))
}

/// Where the first line of a control's label starts below the control's top
/// border edge: the lines are centred in the content box.
pub fn label_top(doc: &Document, fragment: &Fragment) -> Option<LayoutUnit> {
    let node = doc.node(fragment.node_id);
    let lines = node
        .browser_control
        .as_ref()?
        .label
        .as_ref()?
        .split('\n')
        .count();
    let edges = |side: fn(&div_geometry::BoxStrut) -> LayoutUnit| {
        side(&fragment.border) + side(&fragment.padding)
    };
    let (top, bottom) = (edges(|b| b.top), edges(|b| b.bottom));
    let height = LayoutUnit::from_f32(label_line(doc, &node.style).1 * lines as f32);
    let space = fragment.size.height - top - bottom - height;
    Some(top + space.clamp_negative_to_zero() / 2)
}

/// The baseline a control's label gives the line around the control.
pub(crate) fn label_baseline(doc: &dyn LayoutDocument, fragment: &Fragment) -> Option<LayoutUnit> {
    let doc = doc.source_document();
    let ascent = label_line(doc, &doc.node(fragment.node_id).style).0;
    label_top(doc, fragment).map(|top| top + LayoutUnit::from_f32(ascent))
}

/// Whether a select shows its options as a list rather than one at a time.
pub fn is_list_box(doc: &Document, select: NodeId) -> bool {
    doc.attribute(select, "multiple").is_some() || display_size(doc, select) > 1
}

/// HTML's display size of a select.
pub fn display_size(doc: &Document, select: NodeId) -> u32 {
    doc.attribute(select, "size")
        .map(|size| size.trim_start().trim_start_matches('+'))
        .map(|size| &size[..size.bytes().take_while(u8::is_ascii_digit).count()])
        .and_then(|size| size.parse().ok())
        .filter(|size| *size > 0)
        .unwrap_or(if doc.attribute(select, "multiple").is_some() {
            4
        } else {
            1
        })
}

/// The automatic height of a list box's content: its display size in rows as
/// high as its first option.
pub(crate) fn list_box_height(
    doc: &dyn LayoutDocument,
    select: NodeId,
    children: &[Fragment],
) -> Option<LayoutUnit> {
    fn first_option(doc: &Document, fragments: &[Fragment]) -> Option<LayoutUnit> {
        fragments.iter().find_map(|fragment| {
            if fragment.node_id.is_none() {
                return first_option(doc, &fragment.children);
            }
            match doc.node(fragment.node_id).tag {
                ElementTag::Option => Some(fragment.size.height),
                _ => first_option(doc, &fragment.children),
            }
        })
    }
    // An anonymous box is no control, and no node of the document.
    if doc.node(select).form_control != Some(FormControlRole::Select) {
        return None;
    }
    let doc = doc.source_document();
    let node = doc.node(select);
    if node.form_control != Some(FormControlRole::Select)
        || node.browser_control.is_none()
        || !is_list_box(doc, select)
    {
        return None;
    }
    let row = first_option(doc, children)
        .unwrap_or_else(|| LayoutUnit::from_f32(label_line(doc, &node.style).1 + doc.zoomed(1.0)));
    Some(row * display_size(doc, select) as i32)
}
