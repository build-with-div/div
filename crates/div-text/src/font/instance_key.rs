//! Keys for caches of what a [`FontDescription`] resolves to.
//!
//! Two descriptions are the same key only when every field has the same
//! value, floats bit for bit. Lookups borrow the description, so a cache hit
//! allocates nothing.

use std::borrow::Borrow;
use std::hash::{Hash, Hasher};

use div_style::{FontFamily, FontSizeAdjust, FontStyleEnum};

use super::description::{font_cache_key_size, FontDescription};

/// Whether `a` and `b` agree in every field that can change a font or a
/// shaping result, which is all of them.
pub(crate) fn same_description(a: &FontDescription, b: &FontDescription) -> bool {
    a.size.to_bits() == b.size.to_bits()
        && a.specified_size.to_bits() == b.specified_size.to_bits()
        && same_apart_from_size(a, b)
}

fn same_apart_from_size(a: &FontDescription, b: &FontDescription) -> bool {
    // Destructuring names every field, so a new one cannot be left out.
    let FontDescription {
        raster_configuration,
        device_scale_factor,
        family,
        size: _,
        specified_size: _,
        weight,
        stretch,
        style,
        kerning,
        variant_caps,
        variant_ligatures,
        variant_numeric,
        variant_east_asian,
        variant_position,
        variant_alternates,
        variant_emoji,
        size_adjust,
        resolved_from_font_aspect,
        letter_spacing,
        word_spacing,
        text_autospace,
        text_spacing_trim,
        locale,
        font_smoothing,
        text_rendering,
        feature_settings,
        variation_settings,
        font_synthesis_weight,
        font_synthesis_style,
        font_synthesis_small_caps,
        font_synthesis_position,
        font_optical_sizing,
        language_override,
        palette,
        orientation,
        native_control_text,
        embedded_document_text,
        native_button_text_metrics,
    } = a;
    weight.0.to_bits() == b.weight.0.to_bits()
        && stretch.0.to_bits() == b.stretch.0.to_bits()
        && style_bits(style) == style_bits(&b.style)
        && letter_spacing.to_bits() == b.letter_spacing.to_bits()
        && word_spacing.to_bits() == b.word_spacing.to_bits()
        && device_scale_factor.to_bits() == b.device_scale_factor.to_bits()
        && size_adjust_bits(size_adjust) == size_adjust_bits(&b.size_adjust)
        && resolved_from_font_aspect.map(f32::to_bits)
            == b.resolved_from_font_aspect.map(f32::to_bits)
        && *family == b.family
        && *locale == b.locale
        && *raster_configuration == b.raster_configuration
        && *kerning == b.kerning
        && *variant_caps == b.variant_caps
        && *variant_ligatures == b.variant_ligatures
        && *variant_numeric == b.variant_numeric
        && *variant_east_asian == b.variant_east_asian
        && *variant_position == b.variant_position
        && *variant_alternates == b.variant_alternates
        && *variant_emoji == b.variant_emoji
        && *text_autospace == b.text_autospace
        && *text_spacing_trim == b.text_spacing_trim
        && *font_smoothing == b.font_smoothing
        && *text_rendering == b.text_rendering
        && *feature_settings == b.feature_settings
        && variation_settings.len() == b.variation_settings.len()
        && variation_settings
            .iter()
            .zip(&b.variation_settings)
            .all(|(a, b)| a.tag == b.tag && a.value.to_bits() == b.value.to_bits())
        && *font_synthesis_weight == b.font_synthesis_weight
        && *font_synthesis_style == b.font_synthesis_style
        && *font_synthesis_small_caps == b.font_synthesis_small_caps
        && *font_synthesis_position == b.font_synthesis_position
        && *font_optical_sizing == b.font_optical_sizing
        && *language_override == b.language_override
        && *palette == b.palette
        && *orientation == b.orientation
        && *native_control_text == b.native_control_text
        && *embedded_document_text == b.embedded_document_text
        && *native_button_text_metrics == b.native_button_text_metrics
}

fn style_bits(style: &FontStyleEnum) -> (u8, u32) {
    match style {
        FontStyleEnum::Normal => (0, 0),
        FontStyleEnum::Italic => (1, 0),
        FontStyleEnum::Oblique(angle) => (2, angle.to_bits()),
    }
}

fn size_adjust_bits(adjust: &FontSizeAdjust) -> (u8, u32) {
    match adjust {
        FontSizeAdjust::None => (0, 0),
        FontSizeAdjust::ExHeight(value) => (1, value.to_bits()),
        FontSizeAdjust::CapHeight(value) => (2, value.to_bits()),
        FontSizeAdjust::ChWidth(value) => (3, value.to_bits()),
        FontSizeAdjust::IcWidth(value) => (4, value.to_bits()),
        FontSizeAdjust::IcHeight(value) => (5, value.to_bits()),
        FontSizeAdjust::FromFont => (6, 0),
    }
}

/// Hash the fields that usually tell descriptions apart. Equality compares
/// the rest.
pub(crate) fn hash_description<H: Hasher>(description: &FontDescription, state: &mut H) {
    description.size.to_bits().hash(state);
    hash_apart_from_size(description, state);
}

fn hash_apart_from_size<H: Hasher>(description: &FontDescription, state: &mut H) {
    description.weight.0.to_bits().hash(state);
    style_bits(&description.style).hash(state);
    description.letter_spacing.to_bits().hash(state);
    description.word_spacing.to_bits().hash(state);
    description.device_scale_factor.to_bits().hash(state);
    for family in &description.family.families {
        match family {
            FontFamily::Named(name) => name.hash(state),
            FontFamily::Generic(generic) => std::mem::discriminant(generic).hash(state),
        }
    }
    for variation in &description.variation_settings {
        variation.value.to_bits().hash(state);
    }
}

/// What the name in a [`FontInstanceKey`] is.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(super) enum InstanceKind {
    /// A family name, compared without ASCII case.
    Family,
    /// The text a fallback face was looked up for, compared exactly.
    FallbackText,
    /// The family a fallback face was found through. Every text that falls
    /// back to one face shares its font.
    FallbackFace {
        /// The selected typeface's Skia id.
        typeface: u32,
        /// The id of an application face. Its registration order is no
        /// identity: `@font-face` rules are ranked again.
        registration: Option<u64>,
    },
}

/// The parts of a [`FontInstanceKey`], owned or borrowed.
pub(super) trait InstanceKeyParts {
    /// What the name is.
    fn kind(&self) -> InstanceKind;
    /// The name, compared as the kind says.
    fn name(&self) -> &str;
    /// The description. Its sizes are compared by [`font_cache_key_size`],
    /// since sizes with one key share the font made for the first.
    fn description(&self) -> &FontDescription;
}

impl dyn InstanceKeyParts + '_ {
    fn key_size(&self) -> u32 {
        let description = self.description();
        font_cache_key_size(description.size, description.device_scale_factor).to_bits()
    }
}

impl PartialEq for dyn InstanceKeyParts + '_ {
    fn eq(&self, other: &Self) -> bool {
        self.key_size() == other.key_size()
            && self.kind() == other.kind()
            && match self.kind() {
                InstanceKind::Family => self.name().eq_ignore_ascii_case(other.name()),
                InstanceKind::FallbackText | InstanceKind::FallbackFace { .. } => {
                    self.name() == other.name()
                }
            }
            && same_apart_from_size(self.description(), other.description())
    }
}

impl Eq for dyn InstanceKeyParts + '_ {}

impl Hash for dyn InstanceKeyParts + '_ {
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.kind().hash(state);
        for byte in self.name().bytes() {
            state.write_u8(byte.to_ascii_lowercase());
        }
        self.key_size().hash(state);
        hash_apart_from_size(self.description(), state);
    }
}

/// A key found by reference.
pub(super) struct FontInstanceQuery<'a> {
    pub(super) kind: InstanceKind,
    pub(super) name: &'a str,
    pub(super) description: &'a FontDescription,
}

impl InstanceKeyParts for FontInstanceQuery<'_> {
    fn kind(&self) -> InstanceKind {
        self.kind
    }

    fn name(&self) -> &str {
        self.name
    }

    fn description(&self) -> &FontDescription {
        self.description
    }
}

/// Every value that can affect face selection, instantiation, metrics or
/// raster policy. The specified size does not change the font made, so it is
/// not part of the key.
#[derive(Clone, Debug)]
pub(super) struct FontInstanceKey {
    kind: InstanceKind,
    name: String,
    description: FontDescription,
}

impl FontInstanceKey {
    pub(super) fn new(kind: InstanceKind, name: &str, description: &FontDescription) -> Self {
        Self {
            kind,
            name: name.to_owned(),
            description: description.clone(),
        }
    }
}

impl InstanceKeyParts for FontInstanceKey {
    fn kind(&self) -> InstanceKind {
        self.kind
    }

    fn name(&self) -> &str {
        &self.name
    }

    fn description(&self) -> &FontDescription {
        &self.description
    }
}

impl<'a> Borrow<dyn InstanceKeyParts + 'a> for FontInstanceKey {
    fn borrow(&self) -> &(dyn InstanceKeyParts + 'a) {
        self
    }
}

impl PartialEq for FontInstanceKey {
    fn eq(&self, other: &Self) -> bool {
        let this: &dyn InstanceKeyParts = self;
        let other: &dyn InstanceKeyParts = other;
        this == other
    }
}

impl Eq for FontInstanceKey {}

impl Hash for FontInstanceKey {
    fn hash<H: Hasher>(&self, state: &mut H) {
        let this: &dyn InstanceKeyParts = self;
        this.hash(state);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    /// The representation the key had before it compared fields: the
    /// description's debug text, with its sizes replaced by the key size.
    fn debug_key(family: &str, description: &FontDescription) -> (String, String) {
        let mut keyed = description.clone();
        keyed.size = font_cache_key_size(description.size, description.device_scale_factor);
        keyed.specified_size = keyed.size;
        (family.to_ascii_lowercase(), format!("{keyed:?}"))
    }

    fn varied_descriptions() -> Vec<FontDescription> {
        use div_style::*;
        let changes: Vec<Box<dyn Fn(&mut FontDescription)>> = vec![
            Box::new(|_| {}),
            Box::new(|d| d.size = 16.001),
            Box::new(|d| d.size = 16.009),
            Box::new(|d| d.size = 16.22),
            Box::new(|d| d.specified_size = 20.0),
            Box::new(|d| d.device_scale_factor = 1.25),
            Box::new(|d| {
                d.raster_configuration =
                    div_geometry::RasterConfiguration::deterministic_aliased(false)
            }),
            Box::new(|d| d.family = FontFamilyList::generic(GenericFontFamily::Monospace)),
            Box::new(|d| d.family.families.push(FontFamily::Named("Second".into()))),
            Box::new(|d| d.weight = FontWeight::BOLD),
            Box::new(|d| d.stretch = FontStretch::CONDENSED),
            Box::new(|d| d.style = FontStyleEnum::Italic),
            Box::new(|d| d.style = FontStyleEnum::Oblique(0.0)),
            Box::new(|d| d.style = FontStyleEnum::Oblique(-0.0)),
            Box::new(|d| d.kerning = FontKerning::None),
            Box::new(|d| d.variant_caps = FontVariantCaps::SmallCaps),
            Box::new(|d| d.variant_ligatures.common = LigatureState::Disabled),
            Box::new(|d| d.variant_numeric.ordinal = true),
            Box::new(|d| d.variant_east_asian.ruby = true),
            Box::new(|d| d.variant_position = FontVariantPosition::Sub),
            Box::new(|d| d.variant_alternates = FontVariantAlternates::HistoricalForms),
            Box::new(|d| d.variant_emoji = FontVariantEmoji::Emoji),
            Box::new(|d| d.size_adjust = FontSizeAdjust::ExHeight(0.5)),
            Box::new(|d| d.size_adjust = FontSizeAdjust::CapHeight(0.5)),
            Box::new(|d| d.size_adjust = FontSizeAdjust::FromFont),
            Box::new(|d| d.resolved_from_font_aspect = Some(0.5)),
            Box::new(|d| d.letter_spacing = 1.0),
            Box::new(|d| d.letter_spacing = -0.0),
            Box::new(|d| d.word_spacing = 1.0),
            Box::new(|d| d.text_autospace = TextAutospace::NoAutospace),
            Box::new(|d| d.text_spacing_trim = TextSpacingTrim::SpaceAll),
            Box::new(|d| d.locale = Some("ja".into())),
            Box::new(|d| d.font_smoothing = FontSmoothing::Antialiased),
            Box::new(|d| d.text_rendering = TextRendering::GeometricPrecision),
            Box::new(|d| {
                d.feature_settings.push(FontFeature {
                    tag: *b"liga",
                    value: 0,
                })
            }),
            Box::new(|d| {
                d.variation_settings.push(FontVariation {
                    tag: *b"wght",
                    value: 0.0,
                })
            }),
            Box::new(|d| {
                d.variation_settings.push(FontVariation {
                    tag: *b"wght",
                    value: -0.0,
                })
            }),
            Box::new(|d| d.font_synthesis_weight = FontSynthesis::None),
            Box::new(|d| d.font_synthesis_style = FontSynthesis::None),
            Box::new(|d| d.font_synthesis_small_caps = FontSynthesis::None),
            Box::new(|d| d.font_synthesis_position = FontSynthesis::None),
            Box::new(|d| d.font_optical_sizing = FontOpticalSizing::None),
            Box::new(|d| d.language_override = FontLanguageOverride(Some(*b"SRB "))),
            Box::new(|d| d.palette = FontPalette::Custom("--a".into())),
            Box::new(|d| d.palette = FontPalette::Custom("--b".into())),
            Box::new(|d| d.orientation = FontOrientation::VerticalMixed),
            Box::new(|d| d.native_control_text = true),
            Box::new(|d| d.embedded_document_text = true),
            Box::new(|d| d.native_button_text_metrics = true),
        ];
        changes
            .iter()
            .map(|change| {
                let mut description = FontDescription::default();
                change(&mut description);
                description
            })
            .collect()
    }

    #[test]
    fn keys_are_equal_exactly_when_the_debug_text_was() {
        let descriptions = varied_descriptions();
        for (i, a) in descriptions.iter().enumerate() {
            for (j, b) in descriptions.iter().enumerate() {
                for family in ["Family", "FAMILY", "Other"] {
                    let (left, right) = (
                        FontInstanceKey::new(InstanceKind::Family, "Family", a),
                        FontInstanceKey::new(InstanceKind::Family, family, b),
                    );
                    assert_eq!(
                        left == right,
                        debug_key("Family", a) == debug_key(family, b),
                        "descriptions {i} and {j}, family {family}"
                    );
                }
            }
        }
    }

    #[test]
    fn a_borrowed_query_finds_the_owned_key() {
        let descriptions = varied_descriptions();
        let mut map = HashMap::new();
        for description in &descriptions {
            map.entry(FontInstanceKey::new(
                InstanceKind::Family,
                "Family",
                description,
            ))
            .or_insert_with(|| debug_key("Family", description));
        }
        for description in &descriptions {
            let query = FontInstanceQuery {
                kind: InstanceKind::Family,
                name: "fAMILY",
                description,
            };
            let query: &dyn InstanceKeyParts = &query;
            assert_eq!(map.get(query), Some(&debug_key("Family", description)));
        }
    }

    #[test]
    fn the_same_description_also_has_the_same_exact_sizes() {
        let base = FontDescription::default();
        assert!(same_description(&base, &base.clone()));
        for (index, varied) in varied_descriptions().iter().enumerate().skip(1) {
            assert!(!same_description(&base, varied), "description {index}");
        }
    }
}
