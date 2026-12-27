//! An element's style while the user's own colours are in use
//! (`forced-colors: active`; CSS Color Adjustment 1, section 3).

use std::borrow::Cow;

use div_dom::{Namespace, NodeId, SelectionColors};
use div_style::{
    AuthoredStyleContribution, AuthoredStyleDeclarations, CanonicalStyleField, Color,
    ComputedStyle, ForcedColorAdjust, StyleColor, StyleProperty, StyleValue,
};

use crate::Engine;

impl Engine {
    /// `declarations` with the user's colours in place of the page's, as far
    /// as `forced-color-adjust` lets them.
    ///
    /// `declarations` have no CSS-wide keywords any more; `initial` says that
    /// `color` was reset to its initial value. `style` has what the element
    /// inherits.
    pub(crate) fn force_colors<'a>(
        &self,
        declarations: Cow<'a, [AuthoredStyleContribution]>,
        user_agent: Option<&AuthoredStyleDeclarations>,
        style: &mut ComputedStyle,
        parent: &ComputedStyle,
        initial: bool,
    ) -> Cow<'a, [AuthoredStyleContribution]> {
        let Some(palette) = self.document.forced_colors else {
            return declarations;
        };
        let adjust = div_style::forced_color_adjust(&declarations, style.forced_color_adjust);
        let inherited = if initial {
            palette.canvas_text_color()
        } else {
            parent.page_color
        };
        let page_color = self.page_color(&declarations, style, parent, inherited);
        // The colour an element has without a declaration.
        let color = if initial {
            palette.canvas_text_color()
        } else {
            match (adjust, parent.forced_color_adjust) {
                (ForcedColorAdjust::None, _) => parent.page_color,
                (ForcedColorAdjust::PreserveParentColor, _)
                | (ForcedColorAdjust::Auto, ForcedColorAdjust::Auto) => parent.color,
                (ForcedColorAdjust::Auto, _) => palette.canvas_text_color(),
            }
        };
        let leaves_the_pages_colors = adjust == ForcedColorAdjust::Auto
            && parent.forced_color_adjust != ForcedColorAdjust::Auto;
        style.update_derived(|style| {
            style.page_color = page_color;
            style.color = color;
            if leaves_the_pages_colors {
                style.text_fill_color = StyleColor::CurrentColor;
                style.text_stroke_color = StyleColor::CurrentColor;
                style.text_shadow = Vec::new();
                style.caret_color = None;
                style.accent_color = None;
                style.scrollbar_track_color = None;
                style.scrollbar_thumb_color = None;
            }
        });
        if adjust != ForcedColorAdjust::Auto {
            return declarations;
        }
        match div_style::force_colors(&declarations, user_agent, &palette) {
            Some(forced) => Cow::Owned(forced),
            None => declarations,
        }
    }

    /// The `color` the page gives an element.
    fn page_color(
        &self,
        declarations: &[AuthoredStyleContribution],
        style: &ComputedStyle,
        parent: &ComputedStyle,
        inherited: Color,
    ) -> Color {
        let winner = declarations.iter().rev().find(|contribution| {
            contribution
                .fields()
                .contains(CanonicalStyleField::Color)
        });
        match winner.map(AuthoredStyleContribution::value) {
            Some(StyleValue::Color(color)) => *color,
            Some(StyleValue::Contextual(value)) => {
                let context = div_style::LengthContext::without_font(
                    parent.font_size,
                    parent.font_size,
                    self.css_viewport(),
                );
                let dark = self.declares_dark(declarations, style.color_scheme);
                match value
                    .bind_colors(inherited, dark, self.document.forced_colors.as_ref())
                    .resolve(StyleProperty::Color, &context)
                {
                    Some(StyleValue::Color(color)) => color,
                    _ => inherited,
                }
            }
            _ => inherited,
        }
    }

    /// What Chromium's own style sheet says of the elements of a picture: an
    /// outermost `<svg>` keeps its colours, and a `foreignObject` in it does
    /// not (`forced-colors-v1`).
    pub(crate) fn svg_color_adjust(&self, node: NodeId) -> Option<ForcedColorAdjust> {
        let data = self.document.node(node);
        if data.namespace != Namespace::Svg {
            return None;
        }
        let inside =
            !data.parent.is_none() && self.document.node(data.parent).namespace == Namespace::Svg;
        match data.local_name() {
            Some("svg") if !inside => Some(ForcedColorAdjust::PreserveParentColor),
            Some("foreignObject") => Some(ForcedColorAdjust::Auto),
            _ => None,
        }
    }

    /// Whether an element's `::selection` rules give way to the user's
    /// colours.
    pub(crate) fn forces_selection(&self, element: NodeId) -> bool {
        self.document.forced_colors.is_some()
            && self.document.node(element).style.forced_color_adjust == ForcedColorAdjust::Auto
    }

    /// The colours of a selection that no rule gives others.
    pub(crate) fn initial_selection_colors(&self) -> SelectionColors {
        self.document.initial_selection_colors()
    }
}
