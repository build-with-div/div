//! Styles for the `::first-line` pseudo-element.
//!
//! CSS Pseudo-Elements 4 defines which properties apply to `::first-line`
//! ("2.1.2. Styling the ::first-line Pseudo-element") and where the
//! pseudo-element sits in inheritance ("2.1.3. Inheritance and the
//! ::first-line Pseudo-element"): between its originating element and the
//! content of that element's first formatted line.
//!
//! [`FirstLineOverrides`] carries values declared on the pseudo-element.
//! [`build_first_line_style`] turns them into the pseudo-element's own style,
//! [`apply_first_line_overrides`] applies them to an existing style, and
//! [`effective_first_line_style`] selects the style that a block itself gives
//! its first line.

use div_style::{
    Color, ComputedStyle, FontFamilyList, FontStyleEnum, FontWeight, LineHeight, TextDecorationLine,
};

/// A property that [`FirstLineOverrides`] can set on `::first-line`.
///
/// Each one belongs to a group that CSS Pseudo-Elements 4, "2.1.2. Styling the
/// ::first-line Pseudo-element", applies to the pseudo-element.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum FirstLineProperty {
    /// `color`, from the colour properties.
    Color,
    /// `background-color`, from the background properties.
    BackgroundColor,
    /// `font-family`, from the font properties.
    FontFamily,
    /// `font-size`, from the font properties.
    FontSize,
    /// `font-style`, from the font properties.
    FontStyle,
    /// `font-weight`, from the font properties.
    FontWeight,
    /// `letter-spacing`, from the typesetting properties.
    LetterSpacing,
    /// `word-spacing`, from the typesetting properties.
    WordSpacing,
    /// `line-height`, from the inline layout properties.
    LineHeight,
    /// `text-decoration-line`, from the text decoration properties.
    TextDecorationLine,
}

impl FirstLineProperty {
    /// Every property, in declaration order.
    pub const ALL: [Self; 10] = [
        Self::Color,
        Self::BackgroundColor,
        Self::FontFamily,
        Self::FontSize,
        Self::FontStyle,
        Self::FontWeight,
        Self::LetterSpacing,
        Self::WordSpacing,
        Self::LineHeight,
        Self::TextDecorationLine,
    ];
}

/// Computed values declared on a `::first-line` pseudo-element, one field for
/// each [`FirstLineProperty`].
///
/// `None` means that the cascade gave the property no value, so it keeps the
/// value it has by default (CSS Cascade 5, "7. Defaulting").
#[derive(Debug, Clone, PartialEq, Default)]
pub struct FirstLineOverrides {
    /// The `color` value.
    pub color: Option<Color>,
    /// The `background-color` value.
    pub background_color: Option<Color>,
    /// The `font-family` value.
    pub font_family: Option<FontFamilyList>,
    /// The `font-size` value, in pixels.
    pub font_size: Option<f32>,
    /// The `font-style` value.
    pub font_style: Option<FontStyleEnum>,
    /// The `font-weight` value.
    pub font_weight: Option<FontWeight>,
    /// The `letter-spacing` value, in pixels.
    pub letter_spacing: Option<f32>,
    /// The `word-spacing` value, in pixels.
    pub word_spacing: Option<f32>,
    /// The `line-height` value.
    pub line_height: Option<LineHeight>,
    /// The `text-decoration-line` value.
    pub text_decoration_line: Option<TextDecorationLine>,
}

/// Returns `base` with the values in `overrides` in place of its own.
///
/// Properties without an override keep their value from `base`. A value of
/// `base` that is `currentcolor` follows an overridden `color`, because such
/// values resolve again for the first line's fragments (CSS Cascade 5, "4.8.
/// Per-Fragment Value Processing").
///
/// That section asks the same of `em` lengths. A [`ComputedStyle`] has them in
/// pixels, so an overridden `font_size` leaves those of `base` as they are.
pub fn apply_first_line_overrides(
    base: &ComputedStyle,
    overrides: &FirstLineOverrides,
) -> ComputedStyle {
    let mut style = base.derive(|style| {
        if let Some(color) = overrides.color {
            style.color = color;
        }
        if let Some(background_color) = overrides.background_color {
            style.background_color = background_color;
            style.background_current_color = false;
        }
        if let Some(font_family) = &overrides.font_family {
            style.font_family = font_family.clone();
        }
        if let Some(font_size) = overrides.font_size {
            style.font_size = font_size;
        }
        if let Some(font_style) = overrides.font_style {
            style.font_style = font_style;
        }
        if let Some(font_weight) = overrides.font_weight {
            style.font_weight = font_weight;
        }
        if let Some(letter_spacing) = overrides.letter_spacing {
            style.letter_spacing = letter_spacing;
        }
        if let Some(word_spacing) = overrides.word_spacing {
            style.word_spacing = word_spacing;
        }
        if let Some(line_height) = overrides.line_height {
            style.line_height = line_height;
        }
        if let Some(text_decoration_line) = overrides.text_decoration_line {
            style.text_decoration_line = text_decoration_line;
        }
    });
    style.resolve_current_color_dependencies();
    style
}

/// Returns the computed style of the `::first-line` pseudo-element of the
/// element styled by `parent`.
///
/// The pseudo-element inherits from its originating element (CSS
/// Pseudo-Elements 4, "2.1.3. Inheritance and the ::first-line
/// Pseudo-element"). An inherited property without an override therefore has
/// the element's computed value, and any other property has its initial value
/// (CSS Cascade 5, "7.1. Initial Values" and "7.2. Inheritance").
pub fn build_first_line_style(
    parent: &ComputedStyle,
    overrides: &FirstLineOverrides,
) -> ComputedStyle {
    let mut pseudo = ComputedStyle::for_pseudo(parent);
    pseudo.inherit_properties_from(parent);
    apply_first_line_overrides(&pseudo, overrides)
}

/// Returns the style of the `::first-line` pseudo-element of the element
/// styled by `style`, or `None` when nothing is declared on the
/// pseudo-element.
///
/// CSS Pseudo-Elements 4, "2.1. First-Line Text: the ::first-line
/// pseudo-element".
pub fn resolve_first_line_style(style: &ComputedStyle) -> Option<&ComputedStyle> {
    style.first_line_style.as_deref()
}

/// Returns the style that the block styled by `style` gives its first formatted
/// line: that of its own `::first-line` pseudo-element, or `style` itself when
/// nothing is declared on the pseudo-element.
///
/// An ancestor's `::first-line` can apply to the same line, nested outside the
/// block's own (CSS Pseudo-Elements 4, "2.1.1. Finding the First Formatted
/// Line"). It isn't part of the result.
///
/// Later lines are ordinary lines of the block and use `style` (CSS
/// Pseudo-Elements 4, "2.1. First-Line Text: the ::first-line pseudo-element").
pub fn effective_first_line_style(style: &ComputedStyle) -> &ComputedStyle {
    resolve_first_line_style(style).unwrap_or(style)
}

#[cfg(test)]
mod tests {
    use super::*;
    use div_style::TextAlign;

    /// A style that differs from the initial one in every overridable
    /// property.
    fn element_style() -> ComputedStyle {
        ComputedStyle::initial().derive(|style| {
            style.color = Color::BLUE;
            style.background_color = Color::from_rgba8(1, 2, 3, 255);
            style.font_family = FontFamilyList::single("Ahem");
            style.font_size = 20.0;
            style.font_style = FontStyleEnum::Italic;
            style.font_weight = FontWeight::BOLD;
            style.letter_spacing = 1.0;
            style.word_spacing = 2.0;
            style.line_height = LineHeight::Length(30.0);
            style.text_decoration_line = TextDecorationLine::OVERLINE;
        })
    }

    /// Sets `property` to a value that neither [`element_style`] nor the
    /// initial style has.
    fn set(overrides: &mut FirstLineOverrides, property: FirstLineProperty) {
        match property {
            FirstLineProperty::Color => overrides.color = Some(Color::RED),
            FirstLineProperty::BackgroundColor => {
                overrides.background_color = Some(Color::from_rgba8(4, 5, 6, 255));
            }
            FirstLineProperty::FontFamily => {
                overrides.font_family = Some(FontFamilyList::single("First Line"));
            }
            FirstLineProperty::FontSize => overrides.font_size = Some(40.0),
            FirstLineProperty::FontStyle => {
                overrides.font_style = Some(FontStyleEnum::Oblique(10.0));
            }
            FirstLineProperty::FontWeight => overrides.font_weight = Some(FontWeight(250.0)),
            FirstLineProperty::LetterSpacing => overrides.letter_spacing = Some(3.0),
            FirstLineProperty::WordSpacing => overrides.word_spacing = Some(4.0),
            FirstLineProperty::LineHeight => overrides.line_height = Some(LineHeight::Number(3.0)),
            FirstLineProperty::TextDecorationLine => {
                overrides.text_decoration_line = Some(TextDecorationLine::UNDERLINE);
            }
        }
    }

    fn only(property: FirstLineProperty) -> FirstLineOverrides {
        let mut overrides = FirstLineOverrides::default();
        set(&mut overrides, property);
        overrides
    }

    /// The overridable properties in which two styles differ.
    fn differences(left: &ComputedStyle, right: &ComputedStyle) -> Vec<FirstLineProperty> {
        FirstLineProperty::ALL
            .into_iter()
            .filter(|property| match property {
                FirstLineProperty::Color => left.color != right.color,
                FirstLineProperty::BackgroundColor => {
                    left.background_color != right.background_color
                }
                FirstLineProperty::FontFamily => left.font_family != right.font_family,
                FirstLineProperty::FontSize => left.font_size != right.font_size,
                FirstLineProperty::FontStyle => left.font_style != right.font_style,
                FirstLineProperty::FontWeight => left.font_weight != right.font_weight,
                FirstLineProperty::LetterSpacing => left.letter_spacing != right.letter_spacing,
                FirstLineProperty::WordSpacing => left.word_spacing != right.word_spacing,
                FirstLineProperty::LineHeight => left.line_height != right.line_height,
                FirstLineProperty::TextDecorationLine => {
                    left.text_decoration_line != right.text_decoration_line
                }
            })
            .collect()
    }

    #[test]
    fn all_holds_every_property_once_in_declaration_order() {
        // Without a wildcard arm, a new variant has to get a position here.
        fn position(property: FirstLineProperty) -> usize {
            match property {
                FirstLineProperty::Color => 0,
                FirstLineProperty::BackgroundColor => 1,
                FirstLineProperty::FontFamily => 2,
                FirstLineProperty::FontSize => 3,
                FirstLineProperty::FontStyle => 4,
                FirstLineProperty::FontWeight => 5,
                FirstLineProperty::LetterSpacing => 6,
                FirstLineProperty::WordSpacing => 7,
                FirstLineProperty::LineHeight => 8,
                FirstLineProperty::TextDecorationLine => 9,
            }
        }
        let positions = FirstLineProperty::ALL.map(position);
        assert_eq!(positions, [0, 1, 2, 3, 4, 5, 6, 7, 8, 9]);
    }

    #[test]
    fn an_override_changes_its_own_property_and_no_other() {
        let base = element_style();
        for property in FirstLineProperty::ALL {
            let styled = apply_first_line_overrides(&base, &only(property));
            assert_eq!(differences(&base, &styled), [property]);
        }
    }

    #[test]
    fn overrides_combine() {
        let base = element_style();
        let mut overrides = FirstLineOverrides::default();
        for property in FirstLineProperty::ALL {
            set(&mut overrides, property);
        }
        let styled = apply_first_line_overrides(&base, &overrides);
        let values = FirstLineOverrides {
            color: Some(styled.color),
            background_color: Some(styled.background_color),
            font_family: Some(styled.font_family.clone()),
            font_size: Some(styled.font_size),
            font_style: Some(styled.font_style),
            font_weight: Some(styled.font_weight),
            letter_spacing: Some(styled.letter_spacing),
            word_spacing: Some(styled.word_spacing),
            line_height: Some(styled.line_height),
            text_decoration_line: Some(styled.text_decoration_line),
        };
        assert_eq!(values, overrides);
    }

    #[test]
    fn no_overrides_leave_the_base_as_it_is() {
        // As the cascade leaves a style, with every `currentcolor` resolved.
        let mut base = element_style();
        base.resolve_current_color_dependencies();
        let styled = apply_first_line_overrides(&base, &FirstLineOverrides::default());
        assert!(styled == base);
    }

    #[test]
    fn a_currentcolor_background_follows_an_overridden_color() {
        let base = element_style().derive(|style| {
            style.background_color = style.color;
            style.background_current_color = true;
        });
        let styled = apply_first_line_overrides(&base, &only(FirstLineProperty::Color));
        assert_eq!(styled.color, Color::RED);
        assert_eq!(styled.background_color, Color::RED);
    }

    #[test]
    fn an_overridden_background_no_longer_follows_the_color() {
        let base = element_style().derive(|style| {
            style.background_color = style.color;
            style.background_current_color = true;
        });
        let mut overrides = only(FirstLineProperty::Color);
        set(&mut overrides, FirstLineProperty::BackgroundColor);
        let styled = apply_first_line_overrides(&base, &overrides);
        assert_eq!(styled.color, Color::RED);
        assert_eq!(styled.background_color, Color::from_rgba8(4, 5, 6, 255));
        assert!(!styled.background_current_color);
    }

    #[test]
    fn the_pseudo_element_inherits_only_inherited_properties() {
        let parent = element_style().derive(|style| {
            style.text_align = TextAlign::Center;
            style.opacity = 0.5;
        });
        let initial = ComputedStyle::initial();
        let pseudo = build_first_line_style(&parent, &FirstLineOverrides::default());
        // Of the overridable properties, only these two are not inherited.
        let not_inherited = [
            FirstLineProperty::BackgroundColor,
            FirstLineProperty::TextDecorationLine,
        ];
        assert_eq!(differences(&parent, &pseudo), not_inherited);
        assert_eq!(pseudo.background_color, initial.background_color);
        assert_eq!(pseudo.text_decoration_line, initial.text_decoration_line);
        assert_eq!(pseudo.text_align, TextAlign::Center);
        assert_eq!(pseudo.opacity, initial.opacity);
    }

    #[test]
    fn an_override_wins_over_inheritance() {
        let parent = element_style();
        let inherited = build_first_line_style(&parent, &FirstLineOverrides::default());
        for property in FirstLineProperty::ALL {
            let pseudo = build_first_line_style(&parent, &only(property));
            assert_eq!(differences(&inherited, &pseudo), [property]);
        }
    }

    #[test]
    fn the_first_line_uses_the_pseudo_element_only_when_it_has_a_style() {
        let mut block = element_style();
        assert!(resolve_first_line_style(&block).is_none());
        assert_eq!(effective_first_line_style(&block).font_size, 20.0);

        let pseudo = build_first_line_style(&block, &only(FirstLineProperty::FontSize));
        block.update_derived(|style| style.first_line_style = Some(Box::new(pseudo)));
        let resolved = resolve_first_line_style(&block).map(|style| style.font_size);
        assert_eq!(resolved, Some(40.0));
        assert_eq!(effective_first_line_style(&block).font_size, 40.0);
        assert_eq!(block.font_size, 20.0);
    }
}
