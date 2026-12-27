//! `font-size` and `font-weight` keywords that need more than their own
//! declaration: absolute sizes depend on the font family, and `larger`,
//! `smaller`, `bolder` and `lighter` on the parent.
//!
//! CSS Fonts 4, sections 2.2 (`font-weight`) and 2.5 (`font-size`). The sizes
//! and the monospace rule are pinned Chrome 147's, from
//! `tests/fidelity/fixtures/ua-defaults-v1`.

use crate::{FontFamily, FontFamilyList, GenericFontFamily, StyleProperty, StyleValue};

/// The default `font-size` (`medium`), in px.
const MEDIUM: f32 = 16.0;
/// The browser's default size for text in the generic `monospace` family.
const MONOSPACE_MEDIUM: f32 = 13.0;

/// An `<absolute-size>` keyword of `font-size`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[cfg_attr(
    feature = "constructor-tokens",
    derive(crate::constructor_tokens::ConstructorTokens)
)]
pub enum FontSizeKeyword {
    XxSmall,
    XSmall,
    Small,
    Medium,
    Large,
    XLarge,
    XxLarge,
    XxxLarge,
}

impl FontSizeKeyword {
    /// The keyword's size in px. `monospace` is whether the text's only
    /// family is the generic `monospace`, in a browser style.
    pub fn px(self, monospace: bool) -> f32 {
        const SIZES: [f32; 8] = [9.0, 10.0, 13.0, 16.0, 18.0, 24.0, 32.0, 48.0];
        const MONOSPACE: [f32; 8] = [9.0, 10.0, 12.0, 13.0, 16.0, 20.0, 26.0, 39.0];
        (if monospace { MONOSPACE } else { SIZES })[self as usize]
    }
}

/// A font keyword that is resolved against the parent's font.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[cfg_attr(
    feature = "constructor-tokens",
    derive(crate::constructor_tokens::ConstructorTokens)
)]
pub enum FontKeyword {
    /// `font-size: xx-small` to `xxx-large`.
    Size(FontSizeKeyword),
    /// `font-size: larger`.
    Larger,
    /// `font-size: smaller`.
    Smaller,
    /// `font-weight: bolder`.
    Bolder,
    /// `font-weight: lighter`.
    Lighter,
}

impl FontKeyword {
    /// The keyword `input` spells for `property`, if any.
    pub fn parse(property: StyleProperty, input: &str) -> Option<Self> {
        use FontSizeKeyword as Size;
        const SIZES: [(&str, FontKeyword); 10] = [
            ("xx-small", FontKeyword::Size(Size::XxSmall)),
            ("x-small", FontKeyword::Size(Size::XSmall)),
            ("small", FontKeyword::Size(Size::Small)),
            ("medium", FontKeyword::Size(Size::Medium)),
            ("large", FontKeyword::Size(Size::Large)),
            ("x-large", FontKeyword::Size(Size::XLarge)),
            ("xx-large", FontKeyword::Size(Size::XxLarge)),
            ("xxx-large", FontKeyword::Size(Size::XxxLarge)),
            ("larger", FontKeyword::Larger),
            ("smaller", FontKeyword::Smaller),
        ];
        const WEIGHTS: [(&str, FontKeyword); 2] = [
            ("bolder", FontKeyword::Bolder),
            ("lighter", FontKeyword::Lighter),
        ];
        let table: &[(&str, FontKeyword)] = match property {
            StyleProperty::FontSize => &SIZES,
            StyleProperty::FontWeight => &WEIGHTS,
            _ => return None,
        };
        let input = input.trim();
        table
            .iter()
            .find(|(name, _)| input.eq_ignore_ascii_case(name))
            .map(|(_, keyword)| *keyword)
    }

    /// Whether `property` takes this keyword.
    pub fn fits(self, property: StyleProperty) -> bool {
        match self {
            Self::Bolder | Self::Lighter => property == StyleProperty::FontWeight,
            _ => property == StyleProperty::FontSize,
        }
    }

    /// The `font-weight` this keyword gives under a parent of `weight`.
    pub fn weight(self, weight: f32) -> Option<f32> {
        match self {
            Self::Bolder => Some(match weight {
                w if w < 350.0 => 400.0,
                w if w < 550.0 => 700.0,
                w if w < 900.0 => 900.0,
                w => w,
            }),
            Self::Lighter => Some(match weight {
                w if w < 100.0 => w,
                w if w < 550.0 => 100.0,
                w if w < 750.0 => 400.0,
                _ => 700.0,
            }),
            _ => None,
        }
    }

    /// The `font-size` in px this keyword gives under a parent of `size` px.
    pub fn size(self, size: f32, monospace: bool) -> Option<f32> {
        match self {
            Self::Size(keyword) => Some(keyword.px(monospace)),
            Self::Larger => Some(size * 1.2),
            Self::Smaller => Some(size / 1.2),
            _ => None,
        }
    }
}

/// Where an element's computed `font-size` came from. It is inherited, and
/// decides what the size becomes when the family changes to or from the
/// generic `monospace`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct FontSizeBasis {
    /// The size is this keyword's, unscaled.
    pub keyword: Option<FontSizeKeyword>,
    /// The size came from an absolute length somewhere up the tree, so the
    /// family never changes it.
    pub absolute: bool,
}

impl FontSizeBasis {
    /// The initial value, `font-size: medium`.
    pub const INITIAL: Self = Self {
        keyword: Some(FontSizeKeyword::Medium),
        absolute: false,
    };

    /// The size `size` becomes on an element whose family is (`monospace`) or
    /// is not only the generic `monospace`, unlike its parent's.
    pub fn after_family_change(self, size: f32, monospace: bool) -> f32 {
        if self.absolute {
            return size;
        }
        match self.keyword {
            Some(keyword) => keyword.px(monospace),
            None if monospace => size * MONOSPACE_MEDIUM / MEDIUM,
            None => size * MEDIUM / MONOSPACE_MEDIUM,
        }
    }
}

/// Whether the text's only family is the generic `monospace`.
pub fn is_only_monospace(family: &FontFamilyList) -> bool {
    matches!(
        family.families.as_slice(),
        [FontFamily::Generic(GenericFontFamily::Monospace)]
    )
}

/// `value`, if it is a font keyword.
pub fn font_keyword(value: &StyleValue) -> Option<FontKeyword> {
    match value {
        StyleValue::FontKeyword(keyword) => Some(*keyword),
        _ => None,
    }
}
