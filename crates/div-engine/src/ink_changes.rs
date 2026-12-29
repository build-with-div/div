//! Changes of colors, shadows and lines: they alter the picture and nothing
//! else. No box moves, no scroll range grows and nothing else is hit, so a
//! frame after one records the page again and keeps its geometry.

use div_dom::NodeId;
use div_style::{ComputedStyle, InvalidationClass, StyleProperty};

use crate::Engine;

/// Whether the property says only how what is there gets drawn. The list is
/// of properties known to: one that is missing costs time and is right.
pub(crate) fn is_ink(property: StyleProperty) -> bool {
    matches!(
        property,
        StyleProperty::Color
            | StyleProperty::BackgroundColor
            | StyleProperty::BorderTopColor
            | StyleProperty::BorderRightColor
            | StyleProperty::BorderBottomColor
            | StyleProperty::BorderLeftColor
            | StyleProperty::BoxShadow
            | StyleProperty::CaretColor
            | StyleProperty::ColumnRuleColor
            | StyleProperty::OutlineColor
            | StyleProperty::OutlineOffset
            | StyleProperty::OutlineStyle
            | StyleProperty::OutlineWidth
            | StyleProperty::TextDecorationColor
            | StyleProperty::TextDecorationLine
            | StyleProperty::TextDecorationStyle
            | StyleProperty::TextDecorationThickness
            | StyleProperty::TextEmphasisColor
            | StyleProperty::TextShadow
            | StyleProperty::WebkitTextFillColor
            | StyleProperty::WebkitTextStrokeColor
    ) && property.metadata().invalidation == InvalidationClass::Paint
}

/// Whether the property is painted in place and still decides which box takes
/// the pointer: a clip, and the order of the layers. A resting pointer follows
/// a change at the next frame, as it follows a layout or a transform
/// (`clip_path` and `z_index` in
/// `tests/fidelity/fixtures/touch-and-caret-v1/hover.json`). It does not follow
/// `visibility` and `pointer-events` (`invisible` and `no_pointer` there).
pub(crate) fn hover_follows(property: StyleProperty) -> bool {
    matches!(
        property,
        StyleProperty::ClipPath
            | StyleProperty::ClipPathInset
            | StyleProperty::Clip
            | StyleProperty::ZIndex
    )
}

/// Whether the two styles differ in a property that [`hover_follows`].
pub(crate) fn hover_follows_change(before: &ComputedStyle, now: &ComputedStyle) -> bool {
    before.clip_path != now.clip_path
        || before.clip_path_inset != now.clip_path_inset
        || before.clip != now.clip
        || before.z_index != now.z_index
}

/// Whether the two styles differ in nothing but [`is_ink`] properties and in
/// the lines that ancestors draw on the text.
pub(crate) fn differ_in_ink(before: &ComputedStyle, now: &ComputedStyle) -> bool {
    let mut style = before.clone();
    style.update_derived(|style| {
        macro_rules! take {
            ($($field:ident),* $(,)?) => { $(style.$field = now.$field.clone();)* };
        }
        take!(
            color,
            background_color,
            border_top_color,
            border_right_color,
            border_bottom_color,
            border_left_color,
            box_shadow,
            caret_color,
            column_rule_color,
            outline_auto,
            outline_color,
            outline_offset,
            outline_style,
            outline_width,
            text_decoration_color,
            text_decoration_line,
            text_decoration_style,
            text_decoration_thickness,
            decorations,
            text_emphasis_color,
            text_shadow,
            text_fill_color,
            text_stroke_color,
        );
    });
    style == *now
}

impl Engine {
    /// Marks a change of the property's value on `node`.
    pub(crate) fn mark_property_dirty(&mut self, property: StyleProperty, node: NodeId) {
        if is_ink(property) {
            self.mark_ink_dirty(node);
        } else {
            self.dirty.hit_test = true;
            self.mark_dirty_node(property.metadata().invalidation, node);
            if hover_follows(property) {
                self.scroll_motion.moved += 1;
            }
        }
    }

    /// Marks a change of `node` that [`is_ink`] describes.
    pub(crate) fn mark_ink_dirty(&mut self, node: NodeId) {
        let paint = self.dirty.paint;
        self.mark_dirty_node(InvalidationClass::Paint, node);
        self.dirty.paint = paint;
        self.dirty.ink = true;
    }
}
