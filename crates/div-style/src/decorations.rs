//! Text decorations that reach an element from its ancestors.
//!
//! CSS Text Decoration 3, section 2: `text-decoration-line` is not inherited,
//! but the decoration an element makes is drawn on all its in-flow inline
//! content, in that element's colour, style and thickness. It does not reach
//! floats, absolutely positioned descendants or the contents of atomic inlines
//! such as inline blocks.

use std::sync::Arc;

use crate::{
    Color, ComputedStyle, Display, Float, Length, TextDecorationLine, TextDecorationStyle,
    TextDecorationThickness, TextUnderlinePosition,
};

mod underline_position;

/// One decorating element's decoration.
#[derive(Debug, Clone, PartialEq)]
pub struct TextDecoration {
    pub line: TextDecorationLine,
    pub style: TextDecorationStyle,
    pub color: Color,
    pub thickness: TextDecorationThickness,
    pub underline_offset: Length,
    pub underline_position: TextUnderlinePosition,
    /// The decorating element's font size, which an `auto` line follows.
    pub font_size: f32,
}

/// The decorations drawn on an element's text, outermost first.
pub type TextDecorations = Option<Arc<[TextDecoration]>>;

/// Set `style`'s decorations from its parent's and its own.
pub fn propagate(style: &mut ComputedStyle, parent: &ComputedStyle) {
    let blocked = style.float != Float::None
        || style.position.is_absolutely_positioned()
        || matches!(
            style.display,
            Display::InlineBlock | Display::InlineFlex | Display::InlineGrid | Display::InlineTable
        );
    let from_parent = if blocked {
        None
    } else {
        parent.decorations.clone()
    };
    let decorations = if style.text_decoration_line.is_none() {
        from_parent
    } else {
        let own = TextDecoration {
            line: style.text_decoration_line,
            style: style.text_decoration_style,
            color: style
                .text_decoration_color
                .resolve(&style.effective_text_fill_color()),
            thickness: style.text_decoration_thickness,
            underline_offset: style.text_underline_offset.clone(),
            underline_position: style.text_underline_position,
            font_size: style.font_size,
        };
        Some(
            from_parent
                .iter()
                .flat_map(|decorations| decorations.iter().cloned())
                .chain(std::iter::once(own))
                .collect(),
        )
    };
    if decorations != style.decorations {
        style.update_derived(|fields| fields.decorations = decorations);
    }
}

/// `decorations` with its lengths in device pixels.
pub(crate) fn zoomed(decorations: &TextDecorations, zoom: f32) -> TextDecorations {
    decorations.as_ref().map(|decorations| {
        decorations
            .iter()
            .cloned()
            .map(|mut decoration| {
                decoration.font_size *= zoom;
                if let TextDecorationThickness::Length(value) = &mut decoration.thickness {
                    *value *= zoom;
                }
                if decoration.underline_offset.is_fixed() {
                    decoration.underline_offset =
                        Length::px(decoration.underline_offset.value() * zoom);
                }
                decoration
            })
            .collect()
    })
}
