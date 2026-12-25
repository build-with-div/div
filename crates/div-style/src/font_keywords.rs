//! The `font` shorthand.

use crate::literals_box::non_negative;
use crate::shorthand::{component, initial, repeated, unexpected, Longhands, Part, Shorthand};
use crate::{
    parse_value, CssWideKeyword, FontFamily, FontFamilyList, GenericFontFamily, StyleProperty,
    StyleValue,
};

/// The system fonts, which stand alone in place of the other parts.
const SYSTEM_FONTS: [&str; 6] = [
    "caption",
    "icon",
    "menu",
    "message-box",
    "small-caption",
    "status-bar",
];

/// `font-size` and `font-weight` keywords whose longhands take no such value
/// yet: they depend on the user's or the parent's font.
const RELATIVE_KEYWORDS: [&str; 12] = [
    "xx-small",
    "x-small",
    "small",
    "medium",
    "large",
    "x-large",
    "xx-large",
    "xxx-large",
    "larger",
    "smaller",
    "bolder",
    "lighter",
];

/// `[ <font-style> || <font-variant-css2> || <font-weight> ||
/// <font-width-css3> ]? <font-size> [ / <line-height> ]? <font-family>#`.
pub(crate) fn font(shorthand: Shorthand, parts: &[Part]) -> Result<Longhands, String> {
    use StyleProperty as P;
    let waits = |part: &Part, longhand: &str| {
        Err(format!(
            "`{}` in `font`: Div's `{longhand}` does not take this keyword yet",
            part.text
        ))
    };
    if let [part] = parts {
        if SYSTEM_FONTS.iter().any(|name| part.is(name)) {
            return waits(part, "font-family");
        }
    }
    const LEADING: [StyleProperty; 4] = [
        P::FontStyle,
        P::FontVariantCaps,
        P::FontWeight,
        P::FontStretch,
    ];
    let mut leading: [Option<StyleValue>; 4] = Default::default();
    let mut normals = 0;
    let mut index = 0;
    while let Some(part) = parts.get(index) {
        if part.is("normal") {
            // It fits whichever of the four has no part of its own.
            normals += 1;
        } else if let Some((slot, value, length)) = leading_value(&parts[index..]) {
            if leading[slot].replace(value).is_some() {
                return Err(repeated(shorthand, part, LEADING[slot]));
            }
            index += length;
            continue;
        } else {
            break;
        }
        index += 1;
    }
    if normals + leading.iter().flatten().count() > LEADING.len() {
        return Err("`font` has more than four values before its `font-size`".into());
    }
    let Some(size) = parts.get(index) else {
        return Err("`font` needs a `font-size` and a `font-family`".into());
    };
    if RELATIVE_KEYWORDS.iter().any(|keyword| size.is(keyword)) {
        let weight = size.is("bolder") || size.is("lighter");
        return waits(size, if weight { "font-weight" } else { "font-size" });
    }
    if non_negative(&size.text.to_ascii_lowercase()).is_none() {
        return Err(unexpected(shorthand, size, &[P::FontSize]));
    }
    let size = component(shorthand, P::FontSize, size)?;
    index += 1;
    let mut line_height = initial(P::LineHeight);
    if parts.get(index).is_some_and(|part| part.is("/")) {
        let Some(part) = parts.get(index + 1) else {
            return Err("`/` in `font` needs a `line-height`".into());
        };
        let negative = part.text.starts_with('-');
        line_height = component(shorthand, P::LineHeight, part)
            .ok()
            .filter(|_| !negative)
            .ok_or_else(|| unexpected(shorthand, part, &[P::LineHeight]))?;
        index += 2;
    }
    let family = family(shorthand, &parts[index..])?;
    let mut declarations: Longhands = LEADING
        .into_iter()
        .zip(leading)
        .map(|(property, value)| match value {
            Some(value) => (property, value),
            None => initial(property),
        })
        .collect();
    declarations.extend([size, line_height, family]);
    // The rest of the longhands take no part and are only reset.
    declarations.extend(
        shorthand.longhands()[declarations.len()..]
            .iter()
            .map(|property| initial(*property)),
    );
    Ok(declarations)
}

/// The `font-style`, `font-variant-caps`, `font-weight` or `font-stretch` at
/// the start of `parts`: its index in that list, its value and its length.
fn leading_value(parts: &[Part]) -> Option<(usize, StyleValue, usize)> {
    use StyleProperty as P;
    let text = parts[0].text;
    let parse = |property, text: &str| parse_value(property, text).ok();
    if parts[0].is("oblique") {
        if let Some(degrees) = parts.get(1).and_then(|part| degrees(part.text)) {
            // An angle out of range is no `font-size` either, so the
            // declaration is invalid without it.
            if (-90.0..=90.0).contains(&degrees) {
                let value = parse(P::FontStyle, &format!("oblique {degrees}deg"))?;
                return Some((0, value, 2));
            }
        }
    }
    let ident = parts[0].is_ident();
    if ident {
        if let Some(value) = parse(P::FontStyle, text) {
            return Some((0, value, 1));
        }
        if parts[0].is("small-caps") {
            return Some((1, parse(P::FontVariantCaps, text)?, 1));
        }
        if let Some(value) = parse(P::FontStretch, text) {
            return Some((3, value, 1));
        }
    }
    if ident || crate::literals_box::number(text).is_some() {
        return Some((2, parse(P::FontWeight, text)?, 1));
    }
    None
}

fn degrees(text: &str) -> Option<f32> {
    let text = text.to_ascii_lowercase();
    // `grad` ends in `rad`, so it comes first.
    [
        ("deg", 1.0),
        ("grad", 0.9),
        ("rad", 180.0 / std::f32::consts::PI),
        ("turn", 360.0),
    ]
    .into_iter()
    .find_map(|(unit, scale)| {
        crate::literals_box::number(text.strip_suffix(unit)?).map(|number| number * scale)
    })
}

/// `<font-family>#`: strings, or runs of identifiers.
fn family(shorthand: Shorthand, parts: &[Part]) -> Result<(StyleProperty, StyleValue), String> {
    if parts.is_empty() {
        return Err("`font` needs a `font-family` after its `font-size`".into());
    }
    match family_list(parts) {
        Ok(list) => Ok((StyleProperty::FontFamily, StyleValue::FontFamily(list))),
        Err(Some(part)) => Err(unexpected(shorthand, part, &[StyleProperty::FontFamily])),
        Err(None) => Err("`font` has an empty `font-family` name beside a `,`".into()),
    }
}

/// The value of `font-family`.
pub(crate) fn family_literal(input: &str) -> Option<FontFamilyList> {
    family_list(&crate::shorthand::parts(input)).ok()
}

/// The names between the commas, or the first part that belongs to none
/// (`None` if a name is empty).
fn family_list<'p, 'a>(parts: &'p [Part<'a>]) -> Result<FontFamilyList, Option<&'p Part<'a>>> {
    let families = parts
        .split(|part| part.is(","))
        .map(|name| match name {
            [] => Err(None),
            [one] if one.is_string() => Ok(FontFamily::Named(one.decoded())),
            words => {
                if let Some(part) = words.iter().find(|part| !part.is_ident()) {
                    return Err(Some(part));
                }
                if let Some(family) = generic(&words[0]) {
                    // A generic family's name starts no longer one.
                    return match words.get(1) {
                        None => Ok(FontFamily::Generic(family)),
                        Some(second) => Err(Some(second)),
                    };
                }
                if words.len() == 1 && reserved(&words[0]) {
                    return Err(words.first());
                }
                let words: Vec<_> = words.iter().map(Part::decoded).collect();
                Ok(FontFamily::Named(words.join(" ")))
            }
        })
        .collect::<Result<_, _>>()?;
    Ok(FontFamilyList { families })
}

fn generic(part: &Part) -> Option<GenericFontFamily> {
    match part.text.to_ascii_lowercase().as_str() {
        "serif" => Some(GenericFontFamily::Serif),
        "sans-serif" => Some(GenericFontFamily::SansSerif),
        "monospace" => Some(GenericFontFamily::Monospace),
        "cursive" => Some(GenericFontFamily::Cursive),
        "fantasy" => Some(GenericFontFamily::Fantasy),
        "system-ui" => Some(GenericFontFamily::SystemUi),
        "math" => Some(GenericFontFamily::Math),
        "emoji" => Some(GenericFontFamily::Emoji),
        "fangsong" => Some(GenericFontFamily::FangSong),
        "ui-serif" => Some(GenericFontFamily::UiSerif),
        "ui-sans-serif" => Some(GenericFontFamily::UiSansSerif),
        "ui-monospace" => Some(GenericFontFamily::UiMonospace),
        "ui-rounded" => Some(GenericFontFamily::UiRounded),
        _ => None,
    }
}

/// An identifier that names no family on its own without quotes.
fn reserved(part: &Part) -> bool {
    part.is("default") || CssWideKeyword::from_css(part.text).is_some()
}
