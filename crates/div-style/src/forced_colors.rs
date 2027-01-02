//! The user's own colours: `forced-colors: active` (CSS Color Adjustment 1,
//! section 3).
//!
//! A contrast theme names a handful of colours. While one is in use every
//! system colour is one of them, and the colours an author gives give way to
//! them unless `forced-color-adjust` says otherwise.

use crate::media_query::{ColorScheme, ContrastPreference};
use crate::{
    AuthoredStyleContribution, AuthoredStyleDeclarations, CanonicalStyleFields, Color,
    ComputedStyle, CssImage, ForcedColorAdjust, RendererStyleValue, StyleColor, StyleProperty,
    StyleValue, SvgPaintValue,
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
    /// lower case. `Mark`, `SelectedItem` and their texts stay as they are
    /// (Chromium, `forced-colors-v1`).
    pub(crate) fn system_color(&self, name: &str) -> Option<Color> {
        let [red, green, blue] = match name {
            "canvas" | "field" => self.canvas,
            "canvastext" | "fieldtext" => self.canvas_text,
            "linktext" | "visitedtext" | "activetext" => self.link_text,
            "graytext" => self.gray_text,
            "highlight" => return Some(self.highlight_color()),
            "highlighttext" => self.highlight_text,
            "buttonface" => self.button_face,
            "buttontext" | "buttonborder" => self.button_text,
            _ => return None,
        };
        Some(Color::from_rgba8(red, green, blue, 255))
    }

    /// The colour of a value that is one system colour and nothing else.
    fn named(&self, value: &StyleValue) -> Option<Color> {
        match value {
            StyleValue::Contextual(value) => crate::system_colors::used_system_color(
                value.as_str().trim(),
                self.color_scheme() == Some(ColorScheme::Dark),
                crate::UsedColors {
                    forced: Some(self),
                    ..crate::UsedColors::default()
                },
            ),
            _ => None,
        }
    }

    /// `Canvas`.
    pub fn canvas_color(&self) -> Color {
        opaque(self.canvas)
    }

    /// `CanvasText`.
    pub fn canvas_text_color(&self) -> Color {
        opaque(self.canvas_text)
    }

    /// `GrayText`.
    pub fn gray_text_color(&self) -> Color {
        opaque(self.gray_text)
    }

    /// `HighlightText`.
    pub fn highlight_text_color(&self) -> Color {
        opaque(self.highlight_text)
    }

    /// `Highlight`, which lets a fifth of what is behind it show: over white
    /// it is the theme's colour, as far as that can be. So Chromium gives it
    /// for the two palettes of `forced-colors-v1` and for its own blue.
    pub fn highlight_color(&self) -> Color {
        let [red, green, blue] = self
            .highlight
            .map(|channel| ((f32::from(channel) - 51.0) / 0.8).max(0.0) as u8);
        Color::from_rgba8(red, green, blue, 204)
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

fn opaque([red, green, blue]: [u8; 3]) -> Color {
    Color::from_rgba8(red, green, blue, 255)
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

/// Properties that go back to their initial value: shadows, pictures that are
/// drawn from colours, and the colours of scroll bars.
const DROPPED: [StyleProperty; 5] = [
    StyleProperty::BoxShadow,
    StyleProperty::TextShadow,
    StyleProperty::BackgroundImages,
    StyleProperty::ScrollbarTrackColor,
    StyleProperty::ScrollbarThumbColor,
];

/// What an effect may give `property` in place of `value`, on an element whose
/// style without effects is `base`: `None` for a colour, a shadow or a picture
/// drawn from colours, which give way as an author's do. A background keeps
/// how opaque it is.
#[doc(hidden)]
pub fn force_effect(
    property: StyleProperty,
    value: StyleValue,
    base: &ComputedStyle,
    palette: &ForcedColors,
) -> Option<StyleValue> {
    if property == StyleProperty::BackgroundColor {
        let own = base.background_color;
        let color = if own.a == 0.0 {
            palette.canvas_color()
        } else {
            own
        };
        return Some(StyleValue::Color(Color {
            a: alpha(&value),
            ..color
        }));
    }
    let gives_way = COLORS.contains(&property) || DROPPED.contains(&property) && !stays(&value);
    (!gives_way).then_some(value)
}

/// The `forced-color-adjust` of an element with these winning declarations.
#[doc(hidden)]
pub fn forced_color_adjust(
    declarations: &[AuthoredStyleContribution],
    inherited: ForcedColorAdjust,
) -> ForcedColorAdjust {
    match winner(declarations, StyleProperty::ForcedColorAdjust) {
        Some(StyleValue::Renderer(RendererStyleValue::ForcedColorAdjust(value))) => *value,
        _ => inherited,
    }
}

/// The last value declared for `property`.
fn winner(
    declarations: &[AuthoredStyleContribution],
    property: StyleProperty,
) -> Option<&StyleValue> {
    let fields = CanonicalStyleFields::for_property(property);
    declarations
        .iter()
        .rev()
        .find(|contribution| contribution.fields().intersects(fields))
        .map(AuthoredStyleContribution::value)
}

/// `declarations` with every colour that isn't the user's taken out, or `None`
/// when there is nothing to take out.
///
/// `declarations` are an element's winning values, with `var()` written in
/// and logical properties made physical; `inherited` is the `color` of an
/// element that has none of its own, and `dark` its colour scheme. A property
/// goes back to the system colour the user agent alone gives it, or else to its
/// initial value.
#[doc(hidden)]
pub fn force_colors(
    declarations: &[AuthoredStyleContribution],
    user_agent: Option<&AuthoredStyleDeclarations>,
    palette: &ForcedColors,
    inherited: Color,
    dark: bool,
) -> Option<Vec<AuthoredStyleContribution>> {
    let keeps_color = |property, value: &StyleValue| keeps_color(property, value, dark);
    let mut removed = CanonicalStyleFields::EMPTY;
    let mut given = Vec::new();
    let own = |property| {
        user_agent
            .and_then(|own| winner(own.contributions(), property))
            .filter(|value| keeps_color(property, value))
    };
    // `currentcolor` as a colour of its own: an `inset` border in the keyword
    // is drawn in the greys of a control, which are no colours of the user's.
    let current_border = |property| {
        let named = |value| palette.named(value);
        let color = match winner(declarations, StyleProperty::Color) {
            None => inherited,
            Some(value) if keeps_color(StyleProperty::Color, value) => {
                named(value).unwrap_or(inherited)
            }
            Some(_) => own(StyleProperty::Color)
                .and_then(named)
                .unwrap_or_else(|| palette.canvas_text_color()),
        };
        border_color(property, StyleColor::Resolved(color))
    };
    for property in COLORS {
        let Some(value) = winner(declarations, property) else {
            if border_style(property).is_some_and(|style| winner(declarations, style).is_some()) {
                given.extend(
                    current_border(property)
                        .map(|value| AuthoredStyleContribution::new(property, value)),
                );
            }
            continue;
        };
        if keeps_color(property, value)
            && border_color(property, StyleColor::CurrentColor).as_ref() != Some(value)
        {
            continue;
        }
        removed = removed.union(CanonicalStyleFields::for_property(property));
        let used = match property {
            // A colour a box has hides what is behind it, and still does as
            // much of that in the user's colour.
            StyleProperty::BackgroundColor => {
                let base = own(property)
                    .and_then(|value| palette.named(value))
                    .unwrap_or_else(|| palette.canvas_color());
                Some(StyleValue::Color(Color {
                    a: alpha(value),
                    ..base
                }))
            }
            StyleProperty::Color => Some(match own(property) {
                Some(value) => value.clone(),
                None => StyleValue::Color(palette.canvas_text_color()),
            }),
            StyleProperty::Fill => Some(StyleValue::Renderer(RendererStyleValue::Fill(
                SvgPaintValue::Color(StyleColor::Resolved(palette.canvas_text_color())),
            ))),
            StyleProperty::Stroke => Some(StyleValue::Renderer(RendererStyleValue::Stroke(
                SvgPaintValue::Color(StyleColor::Resolved(palette.canvas_text_color())),
            ))),
            _ => own(property)
                .filter(|_| !keeps_color(property, value))
                .cloned()
                .or_else(|| current_border(property)),
        };
        if let Some(value) = used {
            given.push(AuthoredStyleContribution::new(property, value));
        }
    }
    for property in DROPPED {
        if winner(declarations, property).is_some_and(|value| !stays(value)) {
            removed = removed.union(CanonicalStyleFields::for_property(property));
        }
    }
    if removed.is_empty() && given.is_empty() {
        return None;
    }
    let mut result: Vec<_> = declarations
        .iter()
        .filter_map(|contribution| contribution.without(removed))
        .collect();
    result.append(&mut given);
    Some(result)
}

/// The declaration that gives a border's side `color`. Nothing for another
/// property.
fn border_color(property: StyleProperty, color: StyleColor) -> Option<StyleValue> {
    Some(StyleValue::Renderer(match property {
        StyleProperty::BorderTopColor => RendererStyleValue::BorderTopColor(color),
        StyleProperty::BorderRightColor => RendererStyleValue::BorderRightColor(color),
        StyleProperty::BorderBottomColor => RendererStyleValue::BorderBottomColor(color),
        StyleProperty::BorderLeftColor => RendererStyleValue::BorderLeftColor(color),
        _ => return None,
    }))
}

/// The style of the border's side that `property` colours.
fn border_style(property: StyleProperty) -> Option<StyleProperty> {
    match property {
        StyleProperty::BorderTopColor => Some(StyleProperty::BorderTopStyle),
        StyleProperty::BorderRightColor => Some(StyleProperty::BorderRightStyle),
        StyleProperty::BorderBottomColor => Some(StyleProperty::BorderBottomStyle),
        StyleProperty::BorderLeftColor => Some(StyleProperty::BorderLeftStyle),
        _ => None,
    }
}

/// Whether a value's colour stays: a system colour is the user's already, and
/// `currentcolor` follows a colour that is. A background in it would hide the
/// text.
fn keeps_color(property: StyleProperty, value: &StyleValue, dark: bool) -> bool {
    match value {
        StyleValue::Wide(_) => true,
        StyleValue::Contextual(value) => {
            value.names_system_color(property != StyleProperty::BackgroundColor, dark)
        }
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

/// Whether the value of a dropped property may stay: a list of pictures does
/// when one of them is from a file.
fn stays(value: &StyleValue) -> bool {
    match value {
        StyleValue::Wide(_) => true,
        StyleValue::Contextual(value) => value.as_str().to_ascii_lowercase().contains("url("),
        StyleValue::Renderer(RendererStyleValue::BackgroundImages(images)) => {
            images.iter().all(Option::is_none)
                || images
                    .iter()
                    .any(|image| matches!(image, Some(CssImage::Raster(_))))
        }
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
                .bind_colors(Color::BLACK, false, crate::UsedColors::default())
                .resolve(StyleProperty::BackgroundColor, &context)
            {
                Some(StyleValue::Color(color)) => color.a,
                // `background` without a colour.
                _ => 0.0,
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
