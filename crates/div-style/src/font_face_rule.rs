//! `@font-face` rules (CSS Fonts Level 4, section 4).
//!
//! [`FontFaceRule`] is a rule as an adopted sheet holds it. Its descriptors
//! are set one declaration at a time by [`FontFaceRule::set_descriptor`],
//! which leaves the rule as it was when a value is not valid, as CSS drops an
//! invalid declaration. A source that Div could not decode anyway is skipped
//! while `src` is read; `format()` and `tech()` exist for that.

use std::borrow::Cow;

use crate::css_tokens::{component_values, ComponentValue, Token};

/// An `@font-face` rule. A descriptor that is `None` was not given, or is
/// `auto`: the font file itself then says what it covers.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct FontFaceRule {
    pub family: String,
    /// The usable sources, in the order they are tried.
    pub sources: Vec<FontFaceSource>,
    pub weight: Option<(f32, f32)>,
    /// `font-stretch` in percent.
    pub stretch: Option<(f32, f32)>,
    pub style: Option<FontFaceStyle>,
    /// The characters the face is used for; empty for all.
    pub unicode_ranges: Vec<(u32, u32)>,
    pub features: Vec<([u8; 4], u32)>,
    pub variations: Vec<([u8; 4], f32)>,
    /// The metric overrides and the size adjustment, as fractions of the
    /// font size; 1 is `100%`.
    pub ascent_override: Option<f32>,
    pub descent_override: Option<f32>,
    pub line_gap_override: Option<f32>,
    pub size_adjust: Option<f32>,
}

/// Where the font of an `@font-face` rule comes from.
#[derive(Debug, Clone, PartialEq)]
pub enum FontFaceSource {
    /// `local()`: an installed font.
    Local(String),
    /// `url()` as the sheet has it. `stylesheet!` replaces it with the file.
    Url(String),
    /// The font file.
    Data(Cow<'static, [u8]>),
}

/// The `font-style` descriptor.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum FontFaceStyle {
    Normal,
    Italic,
    /// The covered angles in degrees, the smaller first.
    Oblique(f32, f32),
}

/// `oblique` without an angle (CSS Fonts 4, section 2.4).
const DEFAULT_OBLIQUE_ANGLE: f32 = 14.0;

impl FontFaceRule {
    /// Whether the rule can name a face: it has a family and a source.
    pub fn check(&self) -> Result<(), String> {
        if self.family.is_empty() {
            return Err("`@font-face` needs a `font-family`".into());
        }
        if self.sources.is_empty() {
            return Err("`@font-face` needs a `src` that Div can load".into());
        }
        Ok(())
    }

    /// Set one descriptor from its text. On an error the rule is unchanged.
    pub fn set_descriptor(&mut self, name: &str, value: &str) -> Result<(), String> {
        let name = name.trim().to_ascii_lowercase();
        let values: Vec<ComponentValue> = component_values(value);
        let parts: Vec<&ComponentValue> = values
            .iter()
            .filter(|value| !value.is_whitespace())
            .collect();
        let invalid = || {
            format!(
                "`{}` is not valid for `{name}` in `@font-face`",
                value.trim()
            )
        };
        match name.as_str() {
            "font-family" => self.family = family(&parts).ok_or_else(invalid)?,
            "src" => {
                self.sources = sources(&values).ok_or_else(|| {
                    format!("no source of `src` is one Div can load: {}", value.trim())
                })?
            }
            "font-weight" => {
                self.weight = range(&parts, |part| weight(part)).ok_or_else(invalid)?;
            }
            "font-stretch" | "font-width" => {
                self.stretch = range(&parts, |part| stretch(part)).ok_or_else(invalid)?;
            }
            "font-style" => self.style = style(&parts).ok_or_else(invalid)?,
            "unicode-range" => {
                self.unicode_ranges = value
                    .split(',')
                    .map(|range| unicode_range(range.trim()))
                    .collect::<Option<_>>()
                    .ok_or_else(invalid)?;
            }
            "font-feature-settings" => {
                self.features = settings(&values, |value| match value {
                    None => Some(1),
                    Some(ComponentValue::Token(Token::Number {
                        value,
                        integer: true,
                    })) if *value >= 0.0 => Some(*value as u32),
                    Some(value) => match value.ident()?.to_ascii_lowercase().as_str() {
                        "on" => Some(1),
                        "off" => Some(0),
                        _ => None,
                    },
                })
                .ok_or_else(invalid)?;
            }
            "font-variation-settings" => {
                self.variations = settings(&values, |value| match value {
                    // Chromium takes an axis without a value as 1.
                    None => Some(1.0),
                    Some(ComponentValue::Token(Token::Number { value, .. })) => Some(*value as f32),
                    Some(_) => None,
                })
                .ok_or_else(invalid)?;
            }
            "ascent-override" => self.ascent_override = metric(&parts).ok_or_else(invalid)?,
            "descent-override" => self.descent_override = metric(&parts).ok_or_else(invalid)?,
            "line-gap-override" => self.line_gap_override = metric(&parts).ok_or_else(invalid)?,
            "size-adjust" => {
                let [part] = parts.as_slice() else {
                    return Err(invalid());
                };
                self.size_adjust = Some(percentage(part).ok_or_else(invalid)?);
            }
            // The font is there at the first frame, so there is no time in
            // which another one would show.
            "font-display" => {
                let [part] = parts.as_slice() else {
                    return Err(invalid());
                };
                let keyword = part.ident().ok_or_else(invalid)?.to_ascii_lowercase();
                if !["auto", "block", "swap", "fallback", "optional"].contains(&keyword.as_str()) {
                    return Err(invalid());
                }
            }
            _ => return Err(format!("`{name}` is not a descriptor of `@font-face`")),
        }
        Ok(())
    }
}

/// One family name: a string, or identifiers that are not a CSS-wide or
/// generic keyword.
fn family(parts: &[&ComponentValue]) -> Option<String> {
    if let [ComponentValue::Token(Token::String(name))] = parts {
        return (!name.is_empty()).then(|| name.clone());
    }
    let words: Vec<&str> = parts
        .iter()
        .map(|part| part.ident())
        .collect::<Option<_>>()?;
    let reserved = [
        "inherit",
        "initial",
        "unset",
        "revert",
        "revert-layer",
        "default",
        "serif",
        "sans-serif",
        "cursive",
        "fantasy",
        "monospace",
        "system-ui",
        "emoji",
        "math",
        "fangsong",
        "ui-serif",
        "ui-sans-serif",
        "ui-monospace",
        "ui-rounded",
    ];
    if let [word] = words.as_slice() {
        if reserved.contains(&word.to_ascii_lowercase().as_str()) {
            return None;
        }
    }
    (!words.is_empty()).then(|| words.join(" "))
}

/// The usable sources of `src`. One that is not valid, or that Div can't
/// decode, doesn't affect the others. `None` if there is none.
fn sources(values: &[ComponentValue]) -> Option<Vec<FontFaceSource>> {
    let sources: Vec<FontFaceSource> = values
        .split(|value| matches!(value, ComponentValue::Token(Token::Comma)))
        .filter_map(source)
        .collect();
    (!sources.is_empty()).then_some(sources)
}

fn source(values: &[ComponentValue]) -> Option<FontFaceSource> {
    let parts: Vec<&ComponentValue> = values
        .iter()
        .filter(|value| !value.is_whitespace())
        .collect();
    let (first, hints) = parts.split_first()?;
    let url = match first {
        ComponentValue::Token(Token::Url(url)) => url.clone(),
        ComponentValue::Function(name, arguments) => {
            let arguments: Vec<&ComponentValue> = arguments
                .iter()
                .filter(|value| !value.is_whitespace())
                .collect();
            if name.eq_ignore_ascii_case("local") {
                return hints
                    .is_empty()
                    .then(|| family(&arguments).map(FontFaceSource::Local))
                    .flatten();
            }
            match arguments.as_slice() {
                [ComponentValue::Token(Token::String(url))] if name.eq_ignore_ascii_case("url") => {
                    url.clone()
                }
                _ => return None,
            }
        }
        _ => return None,
    };
    if url.is_empty() {
        return None;
    }
    let mut hints = hints.iter().peekable();
    if let Some(ComponentValue::Function(name, arguments)) = hints.peek() {
        if name.eq_ignore_ascii_case("format") {
            if !format_is_known(arguments) {
                return None;
            }
            hints.next();
        }
    }
    if let Some(ComponentValue::Function(name, arguments)) = hints.peek() {
        if name.eq_ignore_ascii_case("tech") {
            if !technologies_are_known(arguments) {
                return None;
            }
            hints.next();
        }
    }
    hints.next().is_none().then_some(FontFaceSource::Url(url))
}

/// The containers Div decodes. The `-variations` names are only strings.
fn format_is_known(arguments: &[ComponentValue]) -> bool {
    let parts: Vec<&ComponentValue> = arguments
        .iter()
        .filter(|value| !value.is_whitespace())
        .collect();
    let formats = ["collection", "opentype", "truetype", "woff", "woff2"];
    match parts.as_slice() {
        [ComponentValue::Token(Token::String(name))] => {
            let name = name.to_ascii_lowercase();
            let name = match name.strip_suffix("-variations") {
                Some("collection") => return false,
                Some(name) => name,
                None => &name,
            };
            formats.contains(&name)
        }
        [part] => part
            .ident()
            .is_some_and(|name| formats.contains(&name.to_ascii_lowercase().as_str())),
        _ => false,
    }
}

/// The technologies Chromium's build has, which Div's text stack shares.
fn technologies_are_known(arguments: &[ComponentValue]) -> bool {
    const KNOWN: &[&str] = &[
        "features-opentype",
        "features-aat",
        "color-colrv0",
        "color-colrv1",
        "color-sbix",
        "color-cbdt",
        "variations",
        "palettes",
    ];
    arguments
        .split(|value| matches!(value, ComponentValue::Token(Token::Comma)))
        .all(|values| {
            let parts: Vec<&ComponentValue> = values
                .iter()
                .filter(|value| !value.is_whitespace())
                .collect();
            matches!(parts.as_slice(), [part] if part
                .ident()
                .is_some_and(|name| KNOWN.contains(&name.to_ascii_lowercase().as_str())))
        })
}

/// `auto`, one value, or two. Two in the wrong order swap.
fn range(
    parts: &[&ComponentValue],
    parse: impl Fn(&ComponentValue) -> Option<f32>,
) -> Option<Option<(f32, f32)>> {
    match parts {
        [part] if is_keyword(part, "auto") => Some(None),
        [part] => parse(part).map(|value| Some((value, value))),
        [first, second] => {
            let (first, second) = (parse(first)?, parse(second)?);
            Some(Some((first.min(second), first.max(second))))
        }
        _ => None,
    }
}

fn is_keyword(value: &ComponentValue, keyword: &str) -> bool {
    value
        .ident()
        .is_some_and(|name| name.eq_ignore_ascii_case(keyword))
}

fn weight(value: &ComponentValue) -> Option<f32> {
    match value {
        ComponentValue::Token(Token::Number { value, .. }) if (1.0..=1000.0).contains(value) => {
            Some(*value as f32)
        }
        _ if is_keyword(value, "normal") => Some(400.0),
        _ if is_keyword(value, "bold") => Some(700.0),
        _ => None,
    }
}

fn stretch(value: &ComponentValue) -> Option<f32> {
    if let ComponentValue::Token(Token::Percentage(value)) = value {
        return (*value >= 0.0).then_some(*value as f32);
    }
    Some(match value.ident()?.to_ascii_lowercase().as_str() {
        "ultra-condensed" => 50.0,
        "extra-condensed" => 62.5,
        "condensed" => 75.0,
        "semi-condensed" => 87.5,
        "normal" => 100.0,
        "semi-expanded" => 112.5,
        "expanded" => 125.0,
        "extra-expanded" => 150.0,
        "ultra-expanded" => 200.0,
        _ => return None,
    })
}

fn style(parts: &[&ComponentValue]) -> Option<Option<FontFaceStyle>> {
    let (keyword, angles) = parts.split_first()?;
    if is_keyword(keyword, "oblique") {
        let angles: Vec<f32> = angles
            .iter()
            .map(|value| angle(value))
            .collect::<Option<_>>()?;
        return match angles.as_slice() {
            [] => Some((DEFAULT_OBLIQUE_ANGLE, DEFAULT_OBLIQUE_ANGLE)),
            [angle] => Some((*angle, *angle)),
            [first, second] => Some((first.min(*second), first.max(*second))),
            _ => None,
        }
        .map(|(first, last)| Some(FontFaceStyle::Oblique(first, last)));
    }
    if !angles.is_empty() {
        return None;
    }
    match keyword.ident()?.to_ascii_lowercase().as_str() {
        "auto" => Some(None),
        "normal" => Some(Some(FontFaceStyle::Normal)),
        "italic" => Some(Some(FontFaceStyle::Italic)),
        _ => None,
    }
}

/// An angle between -90 and 90 degrees.
fn angle(value: &ComponentValue) -> Option<f32> {
    let degrees = match value {
        ComponentValue::Token(Token::Dimension { value, unit, .. }) => {
            match unit.to_ascii_lowercase().as_str() {
                "deg" => *value,
                "grad" => value * 0.9,
                "rad" => value.to_degrees(),
                "turn" => value * 360.0,
                _ => return None,
            }
        }
        ComponentValue::Token(Token::Number { value, .. }) if *value == 0.0 => 0.0,
        _ => return None,
    };
    (-90.0..=90.0).contains(&degrees).then_some(degrees as f32)
}

/// `U+26`, `U+0-7F` or `U+4??` (CSS Syntax 3, section 7).
fn unicode_range(text: &str) -> Option<(u32, u32)> {
    let digits = text
        .strip_prefix("U+")
        .or_else(|| text.strip_prefix("u+"))?;
    let hex = |digits: &str| {
        ((1..=6).contains(&digits.len()) && digits.bytes().all(|byte| byte.is_ascii_hexdigit()))
            .then(|| u32::from_str_radix(digits, 16).ok())
            .flatten()
    };
    let (start, end) = if let Some((start, end)) = digits.split_once('-') {
        (hex(start)?, hex(end)?)
    } else if digits.ends_with('?') {
        let known = digits.trim_end_matches('?');
        if known.contains('?') {
            return None;
        }
        (
            hex(&digits.replace('?', "0"))?,
            hex(&digits.replace('?', "F"))?,
        )
    } else {
        let value = hex(digits)?;
        (value, value)
    };
    (start <= end && end <= 0x10_FFFF).then_some((start, end))
}

/// `normal`, or a list of four-character tags, each with a value or without.
fn settings<T>(
    values: &[ComponentValue],
    parse: impl Fn(Option<&ComponentValue>) -> Option<T>,
) -> Option<Vec<([u8; 4], T)>> {
    let mut parts = values.iter().filter(|value| !value.is_whitespace());
    if let (Some(value), None) = (parts.next(), parts.next()) {
        if is_keyword(value, "normal") {
            return Some(Vec::new());
        }
    }
    values
        .split(|value| matches!(value, ComponentValue::Token(Token::Comma)))
        .map(|values| {
            let parts: Vec<&ComponentValue> = values
                .iter()
                .filter(|value| !value.is_whitespace())
                .collect();
            let (tag, value) = match parts.as_slice() {
                [tag] => (tag, None),
                [tag, value] => (tag, Some(*value)),
                _ => return None,
            };
            let ComponentValue::Token(Token::String(tag)) = tag else {
                return None;
            };
            let tag: [u8; 4] = tag.as_bytes().try_into().ok()?;
            if tag.iter().any(|byte| !(0x20..=0x7e).contains(byte)) {
                return None;
            }
            Some((tag, parse(value)?))
        })
        .collect()
}

/// `normal` or a percentage.
fn metric(parts: &[&ComponentValue]) -> Option<Option<f32>> {
    match parts {
        [part] if is_keyword(part, "normal") => Some(None),
        [part] => percentage(part).map(Some),
        _ => None,
    }
}

fn percentage(value: &ComponentValue) -> Option<f32> {
    match value {
        ComponentValue::Token(Token::Percentage(value)) if *value >= 0.0 => {
            Some((*value / 100.0) as f32)
        }
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn set(name: &str, value: &str) -> Result<FontFaceRule, String> {
        let mut rule = FontFaceRule::default();
        rule.set_descriptor(name, value)?;
        Ok(rule)
    }

    /// The `descriptor_values*` and `invalid_*` sheets of
    /// `tests/fidelity/fixtures/font-face-rule-v1`.
    #[test]
    fn descriptors_take_the_values_chromium_takes() {
        let rule = set("font-style", "oblique 20deg 10deg").unwrap();
        assert_eq!(rule.style, Some(FontFaceStyle::Oblique(10.0, 20.0)));
        assert_eq!(
            set("font-weight", "900 100").unwrap().weight,
            Some((100.0, 900.0))
        );
        assert_eq!(set("font-weight", "auto").unwrap().weight, None);
        assert_eq!(
            set("font-stretch", "semi-expanded").unwrap().stretch,
            Some((112.5, 112.5))
        );
        assert_eq!(
            set("unicode-range", "u+4??, U+0025-00FF, U+61")
                .unwrap()
                .unicode_ranges,
            [(0x400, 0x4ff), (0x25, 0xff), (0x61, 0x61)]
        );
        assert_eq!(
            set(
                "font-feature-settings",
                "\"liga\" off, \"tnum\", \"ss01\" 2"
            )
            .unwrap()
            .features,
            [(*b"liga", 0), (*b"tnum", 1), (*b"ss01", 2)]
        );
        assert_eq!(
            set("font-variation-settings", "\"wght\" 450.5")
                .unwrap()
                .variations,
            [(*b"wght", 450.5)]
        );
        assert_eq!(
            set("ascent-override", "0%").unwrap().ascent_override,
            Some(0.0)
        );
        assert_eq!(
            set("size-adjust", "110.5%").unwrap().size_adjust,
            Some(1.105)
        );
        for display in ["auto", "block", "swap", "fallback", "optional"] {
            assert!(set("font-display", display).is_ok());
        }
        for (name, value) in [
            ("font-style", "oblique 100deg"),
            ("font-style", "slanted"),
            ("font-weight", "0"),
            ("font-weight", "1001"),
            ("font-weight", "bolder"),
            ("font-weight", "100 200 300"),
            ("font-stretch", "-1%"),
            ("font-stretch", "wide"),
            ("unicode-range", "U+110000"),
            ("unicode-range", "U+5-2"),
            ("unicode-range", "61"),
            ("unicode-range", "U+6?1"),
            ("font-feature-settings", "\"toolong\" 1"),
            ("ascent-override", "10px"),
            ("ascent-override", "-5%"),
            ("size-adjust", "-5%"),
            ("size-adjust", "1"),
            ("line-gap-override", "auto"),
            ("font-display", "now"),
            ("font-family", "T, U"),
            ("font-family", "serif"),
            ("font-nonsense", "1"),
        ] {
            assert!(set(name, value).is_err(), "{name}: {value}");
        }
    }

    #[test]
    fn unusable_sources_are_skipped() {
        let urls = |value: &str| {
            set("src", value).map(|rule| {
                rule.sources
                    .into_iter()
                    .map(|source| match source {
                        FontFaceSource::Url(url) => url,
                        FontFaceSource::Local(name) => format!("local {name}"),
                        FontFaceSource::Data(_) => unreachable!(),
                    })
                    .collect::<Vec<_>>()
            })
        };
        for skipped in [
            "url(a) format(\"svg\")",
            "url(a) format(\"embedded-opentype\")",
            "url(a) format(\"nonsense\")",
            "url(a) format(\"woff\", \"truetype\")",
            "url(a) format(woff2-variations)",
            "url(a) tech(nonsense)",
            "url(a) tech(features-graphite)",
            "url(a) tech(incremental)",
            "url(a) tech(variations, color-SVG)",
            "url(a) tech(variations) format(\"truetype\")",
            "nonsense",
        ] {
            assert_eq!(
                urls(&format!("{skipped}, url(b)")).unwrap(),
                ["b"],
                "{skipped}"
            );
            assert!(urls(skipped).is_err(), "{skipped}");
        }
        for used in [
            "url(a)",
            "url(\"a\") format(\"woff2-variations\")",
            "url(a) format(TrueType)",
            "url(a) format(\"TRUETYPE\") tech(variations, palettes)",
            "url(a) format(\"collection\")",
        ] {
            assert_eq!(
                urls(&format!("{used}, url(b)")).unwrap(),
                ["a", "b"],
                "{used}"
            );
        }
        assert_eq!(
            urls("local(Two  Words), local(\"A\")").unwrap(),
            ["local Two Words", "local A"]
        );
    }

    #[test]
    fn an_invalid_value_keeps_the_earlier_one() {
        let mut rule = set("font-weight", "700").unwrap();
        assert!(rule.set_descriptor("font-weight", "bolder").is_err());
        assert_eq!(rule.weight, Some((700.0, 700.0)));
        assert!(rule.check().is_err());
    }
}
