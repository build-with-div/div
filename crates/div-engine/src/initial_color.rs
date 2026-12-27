//! The initial value of `color` is the system colour `CanvasText` (CSS Color
//! 4, section 3.2), which is white in a dark `color-scheme`. It is what the
//! root element has when no rule gives it a colour, and what `color: initial`
//! gives any element.

use std::borrow::Cow;

use div_style::{
    AuthoredStyleContribution, AuthoredStyleDeclarations, CanonicalStyleField, Color, ColorScheme,
    ComputedStyle, CssWideKeyword, RendererStyleValue, StyleValue,
};

use crate::Engine;

/// The value of the last declaration that still owns `field`.
fn winner(
    declarations: &[AuthoredStyleContribution],
    field: CanonicalStyleField,
) -> Option<&StyleValue> {
    declarations
        .iter()
        .rev()
        .find(|contribution| contribution.fields().contains(field))
        .map(AuthoredStyleContribution::value)
}

impl Engine {
    /// Whether an element is drawn dark that has these declarations and, where
    /// none sets `color-scheme`, inherits `inherited`.
    pub(crate) fn declares_dark(
        &self,
        declarations: &[AuthoredStyleContribution],
        inherited: ColorScheme,
    ) -> bool {
        let scheme = match winner(declarations, CanonicalStyleField::ColorScheme) {
            Some(StyleValue::Renderer(RendererStyleValue::ColorScheme(scheme))) => *scheme,
            Some(StyleValue::Wide(CssWideKeyword::Initial)) => ColorScheme::default(),
            _ => inherited,
        };
        scheme.is_dark(self.used_color_scheme() == div_style::media_query::ColorScheme::Dark)
    }

    /// What the root element inherits. It has no parent, so an inherited
    /// `color` is the initial one, in the root's own colour scheme.
    pub(crate) fn root_inherits<'a>(
        &self,
        declarations: &AuthoredStyleDeclarations,
        parent: &'a ComputedStyle,
    ) -> Cow<'a, ComputedStyle> {
        if let Some(palette) = &self.document.forced_colors {
            return Cow::Owned(parent.derive(|style| {
                style.color = palette.canvas_text_color();
                style.page_color = style.color;
            }));
        }
        // A `color-scheme` may come from a custom property.
        let lengths = div_style::math::MathResolver {
            font_size: parent.font_size,
            root_font_size: parent.font_size,
            viewport: self.css_viewport(),
            ch: 0.0,
            ex: 0.0,
            lh: 0.0,
        };
        let declares = declarations.contributions().iter().any(|contribution| {
            contribution
                .fields()
                .contains(CanonicalStyleField::ColorScheme)
        });
        if !declares {
            return Cow::Borrowed(parent);
        }
        let (_, substituted) = crate::custom_properties::substitute(
            declarations,
            &parent.custom_properties,
            &self.rule_set.registered,
            &lengths,
        );
        if !self.declares_dark(&substituted, parent.color_scheme) {
            return Cow::Borrowed(parent);
        }
        Cow::Owned(parent.derive(|style| {
            style.color = Color::WHITE;
        }))
    }
}

/// Whether `color` is reset to its initial value.
pub(crate) fn resets_color(contribution: &AuthoredStyleContribution) -> bool {
    matches!(
        contribution.value(),
        StyleValue::Wide(CssWideKeyword::Initial)
    ) && contribution.fields().contains(CanonicalStyleField::Color)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{NodeHandle, ViewportMetrics};
    use div_dom::ElementTag;

    fn engine() -> Engine {
        Engine::new(ViewportMetrics::from_logical_size(480.0, 400.0, 1.0).unwrap()).unwrap()
    }

    fn add(engine: &mut Engine, parent: NodeHandle, style: &str) -> NodeHandle {
        let node = engine.create_native_element(ElementTag::Div).unwrap();
        engine.set_attribute(node, "style", style).unwrap();
        engine.append_child(parent, node).unwrap();
        node
    }

    fn color(engine: &mut Engine, node: NodeHandle) -> Color {
        engine.update().unwrap();
        engine.computed_style(node).unwrap().color
    }

    // CSS Color 4, section 3.2: `color` is `CanvasText` at first.
    #[test]
    fn a_dark_root_element_has_light_text() {
        for (style, expected) in [
            ("", Color::BLACK),
            ("color-scheme: light", Color::BLACK),
            ("color-scheme: light dark", Color::BLACK),
            ("color-scheme: dark", Color::WHITE),
            ("color-scheme: dark; color: inherit", Color::WHITE),
            ("color-scheme: dark; color: currentcolor", Color::WHITE),
            ("--scheme: dark; color-scheme: var(--scheme)", Color::WHITE),
            ("color-scheme: dark; color: black", Color::BLACK),
            ("color-scheme: dark; color-scheme: initial", Color::BLACK),
        ] {
            let mut engine = engine();
            let root = engine.root();
            engine.set_attribute(root, "style", style).unwrap();
            let child = add(&mut engine, root, "");
            assert_eq!(color(&mut engine, root), expected, "{style}");
            assert_eq!(color(&mut engine, child), expected, "{style}");
        }
    }

    #[test]
    fn a_root_that_allows_both_follows_the_user() {
        let mut engine = engine();
        let root = engine.root();
        engine
            .set_attribute(root, "style", "color-scheme: light dark")
            .unwrap();
        let child = add(&mut engine, root, "");
        use div_style::media_query::ColorScheme::{Dark, Light};
        for (scheme, expected) in [(Dark, Color::WHITE), (Light, Color::BLACK)] {
            engine.set_color_scheme(scheme);
            assert_eq!(color(&mut engine, child), expected);
        }
    }

    // Inside the page `color` is inherited, whatever the scheme there is.
    #[test]
    fn an_element_inherits_its_color_and_resets_it_to_its_own_scheme() {
        let mut engine = engine();
        let root = engine.root();
        for (style, expected) in [
            ("color-scheme: dark", Color::BLACK),
            ("color-scheme: dark; color: initial", Color::WHITE),
            ("color-scheme: dark; all: initial", Color::BLACK),
            ("color: initial", Color::BLACK),
        ] {
            let node = add(&mut engine, root, style);
            assert_eq!(color(&mut engine, node), expected, "{style}");
        }
    }
}
