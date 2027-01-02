//! An element's style while the user's own colours are in use
//! (`forced-colors: active`; CSS Color Adjustment 1, section 3).

use std::borrow::Cow;

use div_dom::{Namespace, NodeId, SelectionColors};
use div_style::media_query::ColorScheme;
use div_style::{
    AuthoredStyleContribution, AuthoredStyleDeclarations, CanonicalStyleField, Color,
    ComputedStyle, ForcedColorAdjust, ForcedColors, StyleColor, StyleProperty, StyleValue,
    UsedColors,
};

use crate::Engine;

impl Engine {
    /// The user's own colours as system colours have them: also on paper,
    /// where nothing else gives way to them (`print-state-v1`).
    pub(crate) fn user_palette(&self) -> Option<&ForcedColors> {
        self.document
            .forced_colors
            .as_ref()
            .or(self.paper_palette.as_ref())
    }

    /// What system colours have in place of the browser's own values.
    pub(crate) fn used_colors(&self) -> UsedColors<'_> {
        UsedColors {
            forced: self.user_palette(),
            platform: self.document.platform_colors(),
        }
    }

    /// Whether `color-scheme: light dark` is dark. On paper it is light,
    /// whatever the user prefers (`print-state-v1`).
    pub(crate) fn prefers_dark_boxes(&self) -> bool {
        self.printing.is_none() && self.used_color_scheme() == ColorScheme::Dark
    }

    /// The document is laid out for paper from now on, or for the window
    /// again: put the user's colours aside or back.
    pub(crate) fn change_colors_for(&mut self, paper: bool) {
        if self.user_palette().is_none() && self.color_scheme() == ColorScheme::Light {
            return;
        }
        if paper {
            self.paper_palette = self.document.forced_colors.take();
        } else {
            self.document.forced_colors = self.paper_palette.take();
        }
        self.restyle_the_document_later();
    }

    /// The declarations of an element that inherits `style`: others when it
    /// keeps the page's colours while the user's own are in use.
    pub(crate) fn declarations_in_use<'a>(
        &self,
        declarations: &'a AuthoredStyleDeclarations,
        style: &ComputedStyle,
    ) -> &'a AuthoredStyleDeclarations {
        let keeps = |kept: &&AuthoredStyleDeclarations| {
            let own = kept.contributions();
            div_style::forced_color_adjust(own, style.forced_color_adjust)
                != ForcedColorAdjust::Auto
        };
        declarations.kept().filter(keeps).unwrap_or(declarations)
    }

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
        let dark = self.declares_dark(&declarations, style.color_scheme);
        let page_color = self.page_color(&declarations, dark, parent, inherited);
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
                // The keyword `inherit` can have brought these.
                if style.background_color.a > 0.0 {
                    style.background_color = Color {
                        a: style.background_color.a,
                        ..palette.canvas_color()
                    };
                }
                style.border_top_color = StyleColor::CurrentColor;
                style.border_right_color = StyleColor::CurrentColor;
                style.border_bottom_color = StyleColor::CurrentColor;
                style.border_left_color = StyleColor::CurrentColor;
                style.outline_color = StyleColor::CurrentColor;
                style.column_rule_color = StyleColor::CurrentColor;
                style.text_decoration_color = StyleColor::CurrentColor;
                style.box_shadow = Vec::new();
            }
        });
        if adjust != ForcedColorAdjust::Auto {
            return declarations;
        }
        match div_style::force_colors(&declarations, user_agent, &palette, color, dark) {
            Some(forced) => Cow::Owned(forced),
            None => declarations,
        }
    }

    /// What an effect gives `property` while the user's own colours are in
    /// use, or `None` when it gives way to them. `own` is the element's style
    /// without effects.
    pub(crate) fn force_effect(
        &self,
        property: StyleProperty,
        value: StyleValue,
        own: &ComputedStyle,
        style: &mut ComputedStyle,
    ) -> Option<StyleValue> {
        let Some(palette) = &self.document.forced_colors else {
            return Some(value);
        };
        if let (StyleProperty::Color, StyleValue::Color(color)) = (property, &value) {
            // Descendants that keep the page's colours inherit it.
            style.update_derived(|style| style.page_color = *color);
        }
        if own.forced_color_adjust != ForcedColorAdjust::Auto {
            return Some(value);
        }
        div_style::force_effect(property, value, own, palette)
    }

    /// The `color` the page gives an element.
    fn page_color(
        &self,
        declarations: &[AuthoredStyleContribution],
        dark: bool,
        parent: &ComputedStyle,
        inherited: Color,
    ) -> Color {
        let winner = declarations
            .iter()
            .rev()
            .find(|contribution| contribution.fields().contains(CanonicalStyleField::Color));
        match winner.map(AuthoredStyleContribution::value) {
            Some(StyleValue::Color(color)) => *color,
            Some(StyleValue::Contextual(value)) => {
                let context = div_style::LengthContext::without_font(
                    parent.em_size(),
                    parent.em_size(),
                    self.css_viewport(),
                );
                match value
                    .bind_colors(
                        inherited,
                        dark,
                        UsedColors {
                            forced: self.document.forced_colors.as_ref(),
                            ..self.used_colors()
                        },
                    )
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

    /// The colours of a selection on `node` that no rule gives others.
    pub(crate) fn initial_selection_colors(&self, node: NodeId) -> SelectionColors {
        let scheme = self.document.node(node).style.color_scheme;
        self.document
            .initial_selection_colors(scheme.is_dark(self.prefers_dark_boxes()))
    }
}
