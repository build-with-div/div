//! The user's own colours: `forced-colors: active` (CSS Color Adjustment 1,
//! section 3).
//!
//! A contrast theme names a handful of colours. While one is in use every
//! system colour is one of them, and the colours an author gives give way to
//! them unless `forced-color-adjust` says otherwise.

use crate::media_query::{ColorScheme, ContrastPreference};
use crate::{
    AuthoredStyleContribution, AuthoredStyleDeclarations, CanonicalStyleFields, Color, CssImage,
    ForcedColorAdjust, RendererStyleValue, StyleColor, StyleProperty, StyleValue, SvgPaintValue,
};

/// The colours of a contrast theme, as red, green and blue.
///
/// They are the ones Windows lets its user choose in "Contrast themes".
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct ForcedColors {
    /// Behind everything: `Canvas`.
    pub canvas: [u8; 3],
    /// Text: `CanvasText`.
    pub canvas_text: [u8; 3],
    /// Links: `LinkText`.
    pub link_text: [u8; 3],
    /// Text of what can't be used now: `GrayText`.
    pub gray_text: [u8; 3],
    /// Behind selected text: `Highlight`.
    pub highlight: [u8; 3],
    /// Selected text: `HighlightText`.
    pub highlight_text: [u8; 3],
    /// Buttons: `ButtonFace`.
    pub button_face: [u8; 3],
    /// Their text: `ButtonText`.
    pub button_text: [u8; 3],
}

impl ForcedColors {
    /// White text on black, with yellow links: a theme to try an app with.
    pub const DARK: Self = Self {
        canvas: [0, 0, 0],
        canvas_text: [255, 255, 255],
        link_text: [255, 255, 0],
        gray_text: [0, 255, 0],
        highlight: [0, 255, 255],
        highlight_text: [0, 0, 0],
        button_face: [0, 0, 0],
        button_text: [255, 255, 255],
    };

    /// Black text on white.
    pub const LIGHT: Self = Self {
        canvas: [255, 255, 255],
        canvas_text: [0, 0, 0],
        link_text: [0, 0, 255],
        gray_text: [96, 0, 0],
        highlight: [0, 0, 128],
        highlight_text: [255, 255, 255],
        button_face: [255, 255, 255],
        button_text: [0, 0, 0],
    };

    /// The system colour called `name`, which is one of the current names in
    /// lower case.
    pub(crate) fn system_color(&self, name: &str) -> Option<Color> {
        let [red, green, blue] = match name {
            "canvas" | "field" => self.canvas,
            "canvastext" | "fieldtext" => self.canvas_text,
            "linktext" | "visitedtext" | "activetext" => self.link_text,
            "graytext" => self.gray_text,
            "highlight" | "selecteditem" | "mark" => self.highlight,
            "highlighttext" | "selecteditemtext" | "marktext" => self.highlight_text,
            "buttonface" => self.button_face,
            "buttontext" | "buttonborder" => self.button_text,
            _ => return None,
        };
        Some(Color::from_rgba8(red, green, blue, 255))
    }

    /// The colour of a value that is one system colour and nothing else.
    fn named(&self, value: &StyleValue) -> Option<Color> {
        match value {
            StyleValue::Contextual(value) => {
                self.system_color(&value.as_str().trim().to_ascii_lowercase())
            }
            _ => None,
        }
    }

    /// `Canvas`.
    pub fn canvas_color(&self) -> Color {
        let [red, green, blue] = self.canvas;
        Color::from_rgba8(red, green, blue, 255)
    }

    /// What `prefers-contrast` says while these colours are in use.
    ///
    /// CSS Color Adjustment 1, section 3.1, asks for `more` or `less` when the
    /// contrast is particularly high or low, and for `custom` between them.
    /// The limits are those of WCAG 2: 7 to 1 for enhanced contrast, 3 to 1 as
    /// the least there may be.
    pub fn contrast(&self) -> ContrastPreference {
        let (text, canvas) = (luminance(self.canvas_text), luminance(self.canvas));
        let ratio = (text.max(canvas) + 0.05) / (text.min(canvas) + 0.05);
        if ratio >= 7.0 {
            ContrastPreference::More
        } else if ratio < 3.0 {
            ContrastPreference::Less
        } else {
            ContrastPreference::Custom
        }
    }

    /// What `prefers-color-scheme` says while these colours are in use: the
    /// scheme `Canvas` belongs to, or `None` when it is neither clearly dark
    /// (Lab lightness under 33%) nor clearly light (over 67%).
    pub fn color_scheme(&self) -> Option<ColorScheme> {
        let y = luminance(self.canvas);
        let lightness = if y > 216.0 / 24389.0 {
            116.0 * y.cbrt() - 16.0
        } else {
            y * 24389.0 / 27.0
        };
        if lightness < 33.0 {
            Some(ColorScheme::Dark)
        } else if lightness > 67.0 {
            Some(ColorScheme::Light)
        } else {
            None
        }
    }
}

/// The relative luminance of an sRGB colour (WCAG 2).
fn luminance(color: [u8; 3]) -> f64 {
    let [red, green, blue] = color.map(|channel| {
        let channel = f64::from(channel) / 255.0;
        if channel <= 0.04045 {
            channel / 12.92
        } else {
            ((channel + 0.055) / 1.055).powf(2.4)
        }
    });
    0.2126 * red + 0.7152 * green + 0.0722 * blue
}

/// Properties whose colour gives way to the user agent's own.
const COLORS: [StyleProperty; 16] = [
    StyleProperty::Color,
    StyleProperty::BackgroundColor,
    StyleProperty::TextDecorationColor,
    StyleProperty::TextEmphasisColor,
    StyleProperty::BorderTopColor,
    StyleProperty::BorderRightColor,
    StyleProperty::BorderBottomColor,
    StyleProperty::BorderLeftColor,
    StyleProperty::OutlineColor,
    StyleProperty::ColumnRuleColor,
    StyleProperty::Fill,
    StyleProperty::Stroke,
    StyleProperty::CaretColor,
    StyleProperty::AccentColor,
    StyleProperty::WebkitTextFillColor,
    StyleProperty::WebkitTextStrokeColor,
];

/// Properties that go back to their initial value: shadows, and pictures
/// that are drawn from colours.
const DROPPED: [StyleProperty; 3] = [
    StyleProperty::BoxShadow,
    StyleProperty::TextShadow,
    StyleProperty::BackgroundImages,
];

/// `declarations` with the author's colours taken out, or `None` when there
/// is nothing to take out.
///
/// `declarations` are an element's winning values, with `var()` written in
/// and logical properties made physical; `user_agent` are the ones its
/// colours go back to. `inherited` is the parent's `forced-color-adjust`.
#[doc(hidden)]
pub fn force_colors(
    declarations: &[AuthoredStyleContribution],
    user_agent: &AuthoredStyleDeclarations,
    palette: &ForcedColors,
    inherited: ForcedColorAdjust,
) -> Option<Vec<AuthoredStyleContribution>> {
    let winner = |property: StyleProperty| {
        let fields = CanonicalStyleFields::for_property(property);
        declarations
            .iter()
            .rev()
            .find(|contribution| contribution.fields().intersects(fields))
            .map(AuthoredStyleContribution::value)
    };
    let adjust = match winner(StyleProperty::ForcedColorAdjust) {
        Some(StyleValue::Renderer(RendererStyleValue::ForcedColorAdjust(value))) => *value,
        _ => inherited,
    };
    if adjust != ForcedColorAdjust::Auto {
        return None;
    }
    let mut removed = CanonicalStyleFields::EMPTY;
    let mut background = None;
    for property in COLORS {
        let Some(value) = winner(property) else {
            continue;
        };
        if keeps_color(value) {
            continue;
        }
        removed = removed.union(CanonicalStyleFields::for_property(property));
        if property == StyleProperty::BackgroundColor {
            background = Some(alpha(value));
        }
    }
    for property in DROPPED {
        if winner(property).is_some_and(|value| !has_only_pictures(value)) {
            removed = removed.union(CanonicalStyleFields::for_property(property));
        }
    }
    if removed.is_empty() {
        return None;
    }
    let mut result: Vec<_> = declarations
        .iter()
        .filter_map(|contribution| contribution.without(removed))
        .collect();
    let own = |property| {
        let fields = CanonicalStyleFields::for_property(property);
        removed.intersects(fields)
    };
    for contribution in user_agent.contributions() {
        if let Some(contribution) = contribution.only(removed) {
            result.push(contribution);
        }
    }
    if let Some(alpha) = background.filter(|_| own(StyleProperty::BackgroundColor)) {
        // A colour the author gives a box hides what is behind it, and still
        // does as much of that in the user's colour.
        let fields = CanonicalStyleFields::for_property(StyleProperty::BackgroundColor);
        let base = user_agent
            .contributions()
            .iter()
            .rev()
            .find(|contribution| contribution.fields().intersects(fields))
            .and_then(|contribution| palette.named(contribution.value()))
            .unwrap_or_else(|| palette.canvas_color());
        result.push(AuthoredStyleContribution::new(
            StyleProperty::BackgroundColor,
            StyleValue::Color(Color { a: alpha, ..base }),
        ));
    }
    Some(result)
}

/// Whether a value's colour stays: a system colour is the user's already, and
/// `currentcolor` and the CSS-wide keywords follow a colour that is.
fn keeps_color(value: &StyleValue) -> bool {
    match value {
        StyleValue::Wide(_) => true,
        StyleValue::Contextual(value) => value.names_system_color(),
        StyleValue::Renderer(value) => matches!(
            value,
            RendererStyleValue::TextDecorationColor(StyleColor::CurrentColor)
                | RendererStyleValue::BorderTopColor(StyleColor::CurrentColor)
                | RendererStyleValue::BorderRightColor(StyleColor::CurrentColor)
                | RendererStyleValue::BorderBottomColor(StyleColor::CurrentColor)
                | RendererStyleValue::BorderLeftColor(StyleColor::CurrentColor)
                | RendererStyleValue::OutlineColor(StyleColor::CurrentColor)
                | RendererStyleValue::ColumnRuleColor(StyleColor::CurrentColor)
                | RendererStyleValue::TextEmphasisColor(StyleColor::CurrentColor)
                | RendererStyleValue::WebkitTextFillColor(StyleColor::CurrentColor)
                | RendererStyleValue::WebkitTextStrokeColor(StyleColor::CurrentColor)
                | RendererStyleValue::CaretColor(None | Some(StyleColor::CurrentColor))
                | RendererStyleValue::AccentColor(None)
                | RendererStyleValue::Fill(
                    SvgPaintValue::None | SvgPaintValue::Color(StyleColor::CurrentColor)
                )
                | RendererStyleValue::Stroke(
                    SvgPaintValue::None | SvgPaintValue::Color(StyleColor::CurrentColor)
                )
        ),
        _ => false,
    }
}

/// Whether a value of a dropped property may stay: pictures from files do.
fn has_only_pictures(value: &StyleValue) -> bool {
    match value {
        StyleValue::Wide(_) => true,
        StyleValue::Renderer(RendererStyleValue::BackgroundImages(images)) => images
            .iter()
            .all(|image| matches!(image, None | Some(CssImage::Raster(_)))),
        _ => false,
    }
}

/// How opaque a colour value is.
fn alpha(value: &StyleValue) -> f32 {
    match value {
        StyleValue::Color(color) => color.a,
        StyleValue::Contextual(value) => {
            let context = crate::LengthContext::without_font(16.0, 16.0, (0.0, 0.0));
            match value
                .bind_colors(Color::BLACK, false, None)
                .resolve(StyleProperty::BackgroundColor, &context)
            {
                Some(StyleValue::Color(color)) => color.a,
                _ => 1.0,
            }
        }
        _ => 1.0,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn contrast_and_scheme_follow_canvas_and_its_text() {
        assert_eq!(ForcedColors::DARK.contrast(), ContrastPreference::More);
        assert_eq!(ForcedColors::DARK.color_scheme(), Some(ColorScheme::Dark));
        assert_eq!(ForcedColors::LIGHT.color_scheme(), Some(ColorScheme::Light));
        // #767676 on white has 4.54 to 1 and #949494 has 3.03 to 1, which WCAG
        // rounds down to its two limits for text; #aaaaaa has 2.32 to 1.
        let on_white = |gray| ForcedColors {
            canvas_text: [gray; 3],
            ..ForcedColors::LIGHT
        };
        assert_eq!(on_white(0x76).contrast(), ContrastPreference::Custom);
        assert_eq!(on_white(0x94).contrast(), ContrastPreference::Custom);
        assert_eq!(on_white(0xaa).contrast(), ContrastPreference::Less);
        // #777777 is Lab lightness 50, neither dark nor light.
        let middle = ForcedColors {
            canvas: [0x77; 3],
            ..ForcedColors::DARK
        };
        assert_eq!(middle.color_scheme(), None);
    }
}
