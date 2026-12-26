//! Value types of the font properties of CSS Fonts 4.
//!
//! Discriminants written out on a `#[repr(u8)]` type are part of the frozen C
//! ABI: new keywords go at the end and existing numbers never change. `Default`
//! gives the initial value of the property.

// ---------------------------------------------------------------------------
// Family
// ---------------------------------------------------------------------------

/// A `<generic-font-family>` keyword (CSS Fonts 4, sections 2.1.2 and 2.1.5).
#[repr(u8)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[cfg_attr(
    feature = "constructor-tokens",
    derive(crate::constructor_tokens::ConstructorTokens)
)]
pub enum GenericFontFamily {
    /// Not a generic family.
    None = 0,
    /// `serif`.
    Serif = 1,
    /// `sans-serif`.
    SansSerif = 2,
    /// `monospace`.
    Monospace = 3,
    /// `cursive`.
    Cursive = 4,
    /// `fantasy`.
    Fantasy = 5,
    /// `system-ui`.
    SystemUi = 6,
    /// `math`.
    Math = 7,
    /// `emoji`: colour emoji. CSS Fonts 4 no longer lists it.
    Emoji = 8,
    /// `fangsong`; the specification writes `generic(fangsong)`.
    FangSong = 9,
    /// `ui-serif`.
    UiSerif = 10,
    /// `ui-sans-serif`.
    UiSansSerif = 11,
    /// `ui-monospace`.
    UiMonospace = 12,
    /// `ui-rounded`.
    UiRounded = 13,
}

impl Default for GenericFontFamily {
    fn default() -> Self {
        Self::None
    }
}

/// One entry of `font-family`.
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(
    feature = "constructor-tokens",
    derive(crate::constructor_tokens::ConstructorTokens)
)]
pub enum FontFamily {
    /// The name of a family.
    Named(String),
    /// A generic family keyword.
    Generic(GenericFontFamily),
}

/// The `font-family` property: families in order of preference
/// (CSS Fonts 4, section 2.1).
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(
    feature = "constructor-tokens",
    derive(crate::constructor_tokens::ConstructorTokens)
)]
pub struct FontFamilyList {
    /// The entries, the preferred one first.
    pub families: Vec<FontFamily>,
}

impl FontFamilyList {
    /// Makes a list of `families`, or `None` if there are none: the property
    /// takes at least one.
    pub fn new(families: impl IntoIterator<Item = FontFamily>) -> Option<Self> {
        let families: Vec<_> = families.into_iter().collect();
        (!families.is_empty()).then_some(Self { families })
    }

    /// Makes a list of one named family.
    pub fn single(name: impl Into<String>) -> Self {
        Self {
            families: vec![FontFamily::Named(name.into())],
        }
    }

    /// Makes a list of one generic family.
    pub fn generic(family: GenericFontFamily) -> Self {
        Self {
            families: vec![FontFamily::Generic(family)],
        }
    }

    /// The initial value. The specification leaves it to the user agent; here
    /// it is `sans-serif`.
    pub fn default_list() -> Self {
        Self::generic(GenericFontFamily::SansSerif)
    }

    /// Adds a named family at the end.
    pub fn push_named(mut self, name: impl Into<String>) -> Self {
        self.families.push(FontFamily::Named(name.into()));
        self
    }

    /// Adds a generic family at the end.
    pub fn push_generic(mut self, family: GenericFontFamily) -> Self {
        self.families.push(FontFamily::Generic(family));
        self
    }

    /// The number of families.
    pub fn len(&self) -> usize {
        self.families.len()
    }

    /// Whether the list has no families.
    pub fn is_empty(&self) -> bool {
        self.families.is_empty()
    }
}

impl Default for FontFamilyList {
    fn default() -> Self {
        Self::default_list()
    }
}

// ---------------------------------------------------------------------------
// Weight, width and slope
// ---------------------------------------------------------------------------

/// The `font-weight` property, as a number from 1 to 1000. The constants are
/// the common weight names of CSS Fonts 4, section 2.2.
#[derive(Debug, Clone, Copy, PartialEq)]
#[cfg_attr(
    feature = "constructor-tokens",
    derive(crate::constructor_tokens::ConstructorTokens)
)]
pub struct FontWeight(pub f32);

impl FontWeight {
    /// Thin, 100.
    pub const THIN: Self = Self(100.0);
    /// Light, 300.
    pub const LIGHT: Self = Self(300.0);
    /// `normal`, 400: the initial value.
    pub const NORMAL: Self = Self(400.0);
    /// Medium, 500.
    pub const MEDIUM: Self = Self(500.0);
    /// Semi-bold, 600.
    pub const SEMI_BOLD: Self = Self(600.0);
    /// `bold`, 700.
    pub const BOLD: Self = Self(700.0);
    /// Extra bold, 800.
    pub const EXTRA_BOLD: Self = Self(800.0);
    /// Black, 900.
    pub const BLACK: Self = Self(900.0);
}

impl Default for FontWeight {
    fn default() -> Self {
        Self::NORMAL
    }
}

/// The `font-width` property, also known as `font-stretch`, as a percentage of
/// the normal width. The constants are its keywords (CSS Fonts 4, section 2.3).
#[derive(Debug, Clone, Copy, PartialEq)]
#[cfg_attr(
    feature = "constructor-tokens",
    derive(crate::constructor_tokens::ConstructorTokens)
)]
pub struct FontStretch(pub f32);

impl FontStretch {
    /// `ultra-condensed`, 50%.
    pub const ULTRA_CONDENSED: Self = Self(50.0);
    /// `extra-condensed`, 62.5%.
    pub const EXTRA_CONDENSED: Self = Self(62.5);
    /// `condensed`, 75%.
    pub const CONDENSED: Self = Self(75.0);
    /// `semi-condensed`, 87.5%.
    pub const SEMI_CONDENSED: Self = Self(87.5);
    /// `normal`, 100%: the initial value.
    pub const NORMAL: Self = Self(100.0);
    /// `semi-expanded`, 112.5%.
    pub const SEMI_EXPANDED: Self = Self(112.5);
    /// `expanded`, 125%.
    pub const EXPANDED: Self = Self(125.0);
    /// `extra-expanded`, 150%.
    pub const EXTRA_EXPANDED: Self = Self(150.0);
    /// `ultra-expanded`, 200%.
    pub const ULTRA_EXPANDED: Self = Self(200.0);
}

impl Default for FontStretch {
    fn default() -> Self {
        Self::NORMAL
    }
}

/// The `font-style` property (CSS Fonts 4, section 2.4).
#[derive(Debug, Clone, Copy, PartialEq)]
#[cfg_attr(
    feature = "constructor-tokens",
    derive(crate::constructor_tokens::ConstructorTokens)
)]
pub enum FontStyleEnum {
    /// `normal`: an upright face.
    Normal,
    /// `italic`: an italic face, or an oblique one without it.
    Italic,
    /// `oblique`: a slant in degrees, clockwise. The bare keyword means 14.
    Oblique(f32),
}

impl Default for FontStyleEnum {
    fn default() -> Self {
        Self::Normal
    }
}

// ---------------------------------------------------------------------------
// Rendering controls
// ---------------------------------------------------------------------------

/// One of the `font-synthesis-*` properties: whether a missing face may be
/// imitated (CSS Fonts 4, section 2.8).
#[repr(u8)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[cfg_attr(
    feature = "constructor-tokens",
    derive(crate::constructor_tokens::ConstructorTokens)
)]
pub enum FontSynthesis {
    /// `auto`: allowed.
    Auto = 0,
    /// `none`: not allowed.
    None = 1,
}

impl Default for FontSynthesis {
    fn default() -> Self {
        Self::Auto
    }
}

/// The `font-optical-sizing` property (CSS Fonts 4, section 8.1).
#[repr(u8)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[cfg_attr(
    feature = "constructor-tokens",
    derive(crate::constructor_tokens::ConstructorTokens)
)]
pub enum FontOpticalSizing {
    /// `auto`: glyph shapes may follow the font size.
    Auto = 0,
    /// `none`: they may not.
    None = 1,
}

impl Default for FontOpticalSizing {
    fn default() -> Self {
        Self::Auto
    }
}

/// The `-webkit-font-smoothing` property. No specification defines it.
#[repr(u8)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[cfg_attr(
    feature = "constructor-tokens",
    derive(crate::constructor_tokens::ConstructorTokens)
)]
pub enum FontSmoothing {
    /// `auto`: the platform's setting.
    Auto = 0,
    /// `none`: no antialiasing.
    None = 1,
    /// `antialiased`: greyscale antialiasing.
    Antialiased = 2,
    /// `subpixel-antialiased`: antialiasing on colour subpixels.
    SubpixelAntialiased = 3,
}

impl Default for FontSmoothing {
    fn default() -> Self {
        Self::Auto
    }
}

/// The `text-rendering` property (SVG 2, section 13.10.2).
#[repr(u8)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[cfg_attr(
    feature = "constructor-tokens",
    derive(crate::constructor_tokens::ConstructorTokens)
)]
pub enum TextRendering {
    /// `auto`: the renderer chooses.
    Auto = 0,
    /// `optimizeSpeed`: speed comes first.
    OptimizeSpeed = 1,
    /// `optimizeLegibility`: legibility comes first.
    OptimizeLegibility = 2,
    /// `geometricPrecision`: exact shapes come first.
    GeometricPrecision = 3,
}

impl Default for TextRendering {
    fn default() -> Self {
        Self::Auto
    }
}

// ---------------------------------------------------------------------------
// Font features and variations
// ---------------------------------------------------------------------------

/// What `font-variant-ligatures` says about one kind of ligature.
#[repr(u8)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[cfg_attr(
    feature = "constructor-tokens",
    derive(crate::constructor_tokens::ConstructorTokens)
)]
pub enum LigatureState {
    /// Not mentioned: the font's default.
    Normal = 0,
    /// Turned on, as by `common-ligatures`.
    Enabled = 1,
    /// Turned off, as by `no-common-ligatures`.
    Disabled = 2,
}

impl Default for LigatureState {
    fn default() -> Self {
        Self::Normal
    }
}

/// The `font-variant-ligatures` property (CSS Fonts 4, section 6.4).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[cfg_attr(
    feature = "constructor-tokens",
    derive(crate::constructor_tokens::ConstructorTokens)
)]
pub struct FontVariantLigatures {
    /// `common-ligatures` or `no-common-ligatures`.
    pub common: LigatureState,
    /// `discretionary-ligatures` or `no-discretionary-ligatures`.
    pub discretionary: LigatureState,
    /// `historical-ligatures` or `no-historical-ligatures`.
    pub historical: LigatureState,
    /// `contextual` or `no-contextual`.
    pub contextual: LigatureState,
}

impl FontVariantLigatures {
    /// The initial value, `normal`.
    pub const NORMAL: Self = Self::all(LigatureState::Normal);

    /// The value `none`: every kind is turned off.
    pub const fn none() -> Self {
        Self::all(LigatureState::Disabled)
    }

    const fn all(state: LigatureState) -> Self {
        Self {
            common: state,
            discretionary: state,
            historical: state,
            contextual: state,
        }
    }
}

impl Default for FontVariantLigatures {
    fn default() -> Self {
        Self::NORMAL
    }
}

/// The `font-variant-position` property (CSS Fonts 4, section 6.5).
#[repr(u8)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[cfg_attr(
    feature = "constructor-tokens",
    derive(crate::constructor_tokens::ConstructorTokens)
)]
pub enum FontVariantPosition {
    /// `normal`.
    Normal = 0,
    /// `sub`: subscript glyphs.
    Sub = 1,
    /// `super`: superscript glyphs.
    Super = 2,
}

impl Default for FontVariantPosition {
    fn default() -> Self {
        Self::Normal
    }
}

/// The `font-variant-caps` property (CSS Fonts 4, section 6.6).
#[repr(u8)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[cfg_attr(
    feature = "constructor-tokens",
    derive(crate::constructor_tokens::ConstructorTokens)
)]
pub enum FontVariantCaps {
    /// `normal`.
    Normal = 0,
    /// `small-caps`: small capitals for lowercase letters.
    SmallCaps = 1,
    /// `all-small-caps`: small capitals for all letters.
    AllSmallCaps = 2,
    /// `petite-caps`: petite capitals for lowercase letters.
    PetiteCaps = 3,
    /// `all-petite-caps`: petite capitals for all letters.
    AllPetiteCaps = 4,
    /// `unicase`: small capitals for uppercase letters only.
    Unicase = 5,
    /// `titling-caps`: capitals made for titles.
    TitlingCaps = 6,
}

impl Default for FontVariantCaps {
    fn default() -> Self {
        Self::Normal
    }
}

/// The `<numeric-figure-values>` of `font-variant-numeric`.
#[repr(u8)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[cfg_attr(
    feature = "constructor-tokens",
    derive(crate::constructor_tokens::ConstructorTokens)
)]
pub enum NumericFigure {
    /// Neither keyword was given.
    Normal = 0,
    /// `lining-nums`.
    LiningNums = 1,
    /// `oldstyle-nums`.
    OldstyleNums = 2,
}

impl Default for NumericFigure {
    fn default() -> Self {
        Self::Normal
    }
}

/// The `<numeric-spacing-values>` of `font-variant-numeric`.
#[repr(u8)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[cfg_attr(
    feature = "constructor-tokens",
    derive(crate::constructor_tokens::ConstructorTokens)
)]
pub enum NumericSpacing {
    /// Neither keyword was given.
    Normal = 0,
    /// `proportional-nums`.
    ProportionalNums = 1,
    /// `tabular-nums`.
    TabularNums = 2,
}

impl Default for NumericSpacing {
    fn default() -> Self {
        Self::Normal
    }
}

/// The `<numeric-fraction-values>` of `font-variant-numeric`.
#[repr(u8)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[cfg_attr(
    feature = "constructor-tokens",
    derive(crate::constructor_tokens::ConstructorTokens)
)]
pub enum NumericFraction {
    /// Neither keyword was given.
    Normal = 0,
    /// `diagonal-fractions`.
    DiagonalFractions = 1,
    /// `stacked-fractions`.
    StackedFractions = 2,
}

impl Default for NumericFraction {
    fn default() -> Self {
        Self::Normal
    }
}

/// The `font-variant-numeric` property (CSS Fonts 4, section 6.7).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[cfg_attr(
    feature = "constructor-tokens",
    derive(crate::constructor_tokens::ConstructorTokens)
)]
pub struct FontVariantNumeric {
    /// Style of the figures.
    pub figure: NumericFigure,
    /// Width of the figures.
    pub spacing: NumericSpacing,
    /// Style of fractions.
    pub fraction: NumericFraction,
    /// `ordinal`: raised letters after ordinal numbers.
    pub ordinal: bool,
    /// `slashed-zero`: a zero with a slash.
    pub slashed_zero: bool,
}

impl FontVariantNumeric {
    /// The initial value, `normal`.
    pub const NORMAL: Self = Self {
        figure: NumericFigure::Normal,
        spacing: NumericSpacing::Normal,
        fraction: NumericFraction::Normal,
        ordinal: false,
        slashed_zero: false,
    };
}

impl Default for FontVariantNumeric {
    fn default() -> Self {
        Self::NORMAL
    }
}

/// The `font-variant-alternates` property (CSS Fonts 4, section 6.8), without
/// its functions.
#[repr(u8)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[cfg_attr(
    feature = "constructor-tokens",
    derive(crate::constructor_tokens::ConstructorTokens)
)]
pub enum FontVariantAlternates {
    /// `normal`.
    Normal = 0,
    /// `historical-forms`.
    HistoricalForms = 1,
}

impl Default for FontVariantAlternates {
    fn default() -> Self {
        Self::Normal
    }
}

/// The `<east-asian-variant-values>` of `font-variant-east-asian`.
#[repr(u8)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[cfg_attr(
    feature = "constructor-tokens",
    derive(crate::constructor_tokens::ConstructorTokens)
)]
pub enum EastAsianForm {
    /// No keyword was given.
    Normal = 0,
    /// `jis78`.
    Jis78 = 1,
    /// `jis83`.
    Jis83 = 2,
    /// `jis90`.
    Jis90 = 3,
    /// `jis04`.
    Jis04 = 4,
    /// `simplified`.
    Simplified = 5,
    /// `traditional`.
    Traditional = 6,
}

impl Default for EastAsianForm {
    fn default() -> Self {
        Self::Normal
    }
}

/// The `<east-asian-width-values>` of `font-variant-east-asian`.
#[repr(u8)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[cfg_attr(
    feature = "constructor-tokens",
    derive(crate::constructor_tokens::ConstructorTokens)
)]
pub enum EastAsianWidth {
    /// Neither keyword was given.
    Normal = 0,
    /// `full-width`.
    FullWidth = 1,
    /// `proportional-width`.
    ProportionalWidth = 2,
}

impl Default for EastAsianWidth {
    fn default() -> Self {
        Self::Normal
    }
}

/// The `font-variant-east-asian` property (CSS Fonts 4, section 6.10).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[cfg_attr(
    feature = "constructor-tokens",
    derive(crate::constructor_tokens::ConstructorTokens)
)]
pub struct FontVariantEastAsian {
    /// Which forms of the characters.
    pub form: EastAsianForm,
    /// Width of the characters.
    pub width: EastAsianWidth,
    /// `ruby`: glyphs made for ruby text.
    pub ruby: bool,
}

impl FontVariantEastAsian {
    /// The initial value, `normal`.
    pub const NORMAL: Self = Self {
        form: EastAsianForm::Normal,
        width: EastAsianWidth::Normal,
        ruby: false,
    };
}

impl Default for FontVariantEastAsian {
    fn default() -> Self {
        Self::NORMAL
    }
}

/// One entry of `font-feature-settings` (CSS Fonts 4, section 6.12).
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(
    feature = "constructor-tokens",
    derive(crate::constructor_tokens::ConstructorTokens)
)]
pub struct FontFeature {
    /// The OpenType feature tag.
    pub tag: [u8; 4],
    /// The feature's value: 0 is off, 1 is on, and higher numbers pick a glyph.
    pub value: u32,
}

/// One entry of `font-variation-settings` (CSS Fonts 4, section 8.2).
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(
    feature = "constructor-tokens",
    derive(crate::constructor_tokens::ConstructorTokens)
)]
pub struct FontVariation {
    /// The OpenType variation axis tag.
    pub tag: [u8; 4],
    /// The position on the axis.
    pub value: f32,
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Checks that the listed variants are numbered 0, 1, 2 and so on, which is
    /// how the C ABI numbers them.
    macro_rules! assert_numbered {
        ($($type:ident: $($variant:ident)+;)+) => {$(
            let numbers = [$($type::$variant as u8),+];
            assert!(
                numbers.iter().copied().eq(0..numbers.len() as u8),
                "{}: {numbers:?}",
                stringify!($type),
            );
            assert_eq!(size_of::<$type>(), 1, "{}", stringify!($type));
        )+};
    }

    #[test]
    fn discriminants_are_the_abi_numbers() {
        assert_numbered! {
            GenericFontFamily: None Serif SansSerif Monospace Cursive Fantasy SystemUi Math Emoji
                FangSong UiSerif UiSansSerif UiMonospace UiRounded;
            FontSynthesis: Auto None;
            FontOpticalSizing: Auto None;
            FontSmoothing: Auto None Antialiased SubpixelAntialiased;
            TextRendering: Auto OptimizeSpeed OptimizeLegibility GeometricPrecision;
            LigatureState: Normal Enabled Disabled;
            FontVariantPosition: Normal Sub Super;
            FontVariantCaps: Normal SmallCaps AllSmallCaps PetiteCaps AllPetiteCaps Unicase
                TitlingCaps;
            NumericFigure: Normal LiningNums OldstyleNums;
            NumericSpacing: Normal ProportionalNums TabularNums;
            NumericFraction: Normal DiagonalFractions StackedFractions;
            FontVariantAlternates: Normal HistoricalForms;
            EastAsianForm: Normal Jis78 Jis83 Jis90 Jis04 Simplified Traditional;
            EastAsianWidth: Normal FullWidth ProportionalWidth;
        }
    }

    #[test]
    fn defaults_are_the_initial_values() {
        assert_eq!(FontWeight::default(), FontWeight(400.0));
        assert_eq!(FontStretch::default(), FontStretch(100.0));
        assert_eq!(FontStyleEnum::default(), FontStyleEnum::Normal);
        assert_eq!(FontSynthesis::default(), FontSynthesis::Auto);
        assert_eq!(FontOpticalSizing::default(), FontOpticalSizing::Auto);
        assert_eq!(FontSmoothing::default(), FontSmoothing::Auto);
        assert_eq!(TextRendering::default(), TextRendering::Auto);
        assert_eq!(FontVariantPosition::default(), FontVariantPosition::Normal);
        assert_eq!(FontVariantCaps::default(), FontVariantCaps::Normal);
        assert_eq!(
            FontVariantAlternates::default(),
            FontVariantAlternates::Normal
        );
    }

    /// `normal` has to equal a value in which no keyword was given, because
    /// parsers start from it and add keywords.
    #[test]
    fn normal_variants_mention_no_keyword() {
        assert_eq!(
            FontVariantLigatures::default(),
            FontVariantLigatures {
                common: LigatureState::default(),
                discretionary: LigatureState::default(),
                historical: LigatureState::default(),
                contextual: LigatureState::default(),
            }
        );
        assert_eq!(
            FontVariantNumeric::default(),
            FontVariantNumeric {
                figure: NumericFigure::default(),
                spacing: NumericSpacing::default(),
                fraction: NumericFraction::default(),
                ordinal: false,
                slashed_zero: false,
            }
        );
        assert_eq!(
            FontVariantEastAsian::default(),
            FontVariantEastAsian {
                form: EastAsianForm::default(),
                width: EastAsianWidth::default(),
                ruby: false,
            }
        );
    }

    #[test]
    fn no_ligatures_turns_every_kind_off() {
        let FontVariantLigatures {
            common,
            discretionary,
            historical,
            contextual,
        } = FontVariantLigatures::none();
        for state in [common, discretionary, historical, contextual] {
            assert_eq!(state, LigatureState::Disabled);
        }
    }

    #[test]
    fn weight_names_follow_the_table() {
        let weights = [
            FontWeight::THIN,
            FontWeight::LIGHT,
            FontWeight::NORMAL,
            FontWeight::MEDIUM,
            FontWeight::SEMI_BOLD,
            FontWeight::BOLD,
            FontWeight::EXTRA_BOLD,
            FontWeight::BLACK,
        ];
        assert_eq!(
            weights.map(|weight| weight.0),
            [100.0, 300.0, 400.0, 500.0, 600.0, 700.0, 800.0, 900.0]
        );
    }

    #[test]
    fn width_keywords_follow_the_table() {
        let widths = [
            FontStretch::ULTRA_CONDENSED,
            FontStretch::EXTRA_CONDENSED,
            FontStretch::CONDENSED,
            FontStretch::SEMI_CONDENSED,
            FontStretch::NORMAL,
            FontStretch::SEMI_EXPANDED,
            FontStretch::EXPANDED,
            FontStretch::EXTRA_EXPANDED,
            FontStretch::ULTRA_EXPANDED,
        ];
        assert_eq!(
            widths.map(|width| width.0),
            [50.0, 62.5, 75.0, 87.5, 100.0, 112.5, 125.0, 150.0, 200.0]
        );
    }

    #[test]
    fn family_lists_keep_their_order() {
        let list = FontFamilyList::single("Inter")
            .push_named(String::from("Arial"))
            .push_generic(GenericFontFamily::Serif);
        let entries = [
            FontFamily::Named("Inter".into()),
            FontFamily::Named("Arial".into()),
            FontFamily::Generic(GenericFontFamily::Serif),
        ];
        assert_eq!(list.families, entries);
        assert_eq!(list.len(), 3);
        assert!(!list.is_empty());
        assert_eq!(FontFamilyList::new(entries), Some(list));
    }

    #[test]
    fn a_family_list_needs_a_family() {
        assert_eq!(FontFamilyList::new([]), None);
        assert_eq!(
            FontFamilyList::default().families,
            [FontFamily::Generic(GenericFontFamily::SansSerif)]
        );
    }
}
