//! Texts of `list-style-type`: a marker string or a counter style's name.
//!
//! Style values are copied often and compared often, so a text is kept once
//! for the whole program and stands for itself by its address.

use std::collections::HashSet;
use std::sync::{LazyLock, Mutex};

pub mod styles;

/// A text that is kept once.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub struct Name(&'static str);

impl Name {
    pub fn new(text: &str) -> Self {
        static NAMES: LazyLock<Mutex<HashSet<&'static str>>> = LazyLock::new(Default::default);
        let mut names = NAMES.lock().unwrap_or_else(|error| error.into_inner());
        if let Some(name) = names.get(text) {
            return Self(name);
        }
        let name: &'static str = Box::leak(text.to_owned().into_boxed_str());
        names.insert(name);
        Self(name)
    }

    pub fn as_str(self) -> &'static str {
        self.0
    }
}

impl std::fmt::Debug for Name {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        std::fmt::Debug::fmt(self.0, formatter)
    }
}

// CSS Counter Styles 3: predefined names are ASCII case-insensitive;
// names of author counter styles are case-sensitive.
const KEYWORDS: &[(&str, crate::ListStyleType)] = &{
    use crate::ListStyleType::*;
    [
        ("none", None),
        ("disc", Disc),
        ("circle", Circle),
        ("square", Square),
        ("disclosure-open", DisclosureOpen),
        ("disclosure-closed", DisclosureClosed),
        ("decimal", Decimal),
        ("decimal-leading-zero", DecimalLeadingZero),
        ("lower-alpha", LowerAlpha),
        ("upper-alpha", UpperAlpha),
        ("lower-roman", LowerRoman),
        ("upper-roman", UpperRoman),
        ("lower-greek", LowerGreek),
    ]
};

/// Parse a predefined counter style, a custom name or a marker string.
pub(crate) fn list_style_type(input: &str) -> Option<crate::ListStyleType> {
    let parts = crate::shorthand::parts(input);
    let [part] = parts.as_slice() else {
        return None;
    };
    if part.is_string() {
        return Some(crate::ListStyleType::String(Name::new(&part.decoded())));
    }
    if !part.is_ident() {
        return None;
    }
    let name = part.decoded();
    let is = |keyword: &&str| name.eq_ignore_ascii_case(keyword);
    if let Some((_, value)) = KEYWORDS.iter().find(|(keyword, _)| is(keyword)) {
        return Some(*value);
    }
    if is(&"lower-latin") {
        return Some(crate::ListStyleType::LowerAlpha);
    }
    if is(&"upper-latin") {
        return Some(crate::ListStyleType::UpperAlpha);
    }
    counter_style_name(&name).map(crate::ListStyleType::Unknown)
}

/// The name of a counter style that has no keyword of its own here: any but
/// `none` and the words every property takes (CSS Values 4, section 4.2). A
/// predefined name gets its own spelling.
fn counter_style_name(name: &str) -> Option<Name> {
    let reserved = [
        "none",
        "initial",
        "inherit",
        "unset",
        "revert",
        "revert-layer",
        "default",
    ];
    if reserved.iter().any(|word| name.eq_ignore_ascii_case(word)) {
        return None;
    }
    Some(Name::new(
        styles::predefined_name(name).unwrap_or(name),
    ))
}

/// The `<counter-style>` of `counter()` and `counters()`.
pub(crate) fn counter_style(part: &crate::shorthand::Part) -> Option<crate::CounterStyle> {
    use crate::CounterStyle::*;

    if !part.is_ident() {
        return None;
    }
    let name = part.decoded();
    let keywords = [
        ("decimal", Decimal),
        ("decimal-leading-zero", DecimalLeadingZero),
        ("lower-alpha", LowerAlpha),
        ("lower-latin", LowerAlpha),
        ("upper-alpha", UpperAlpha),
        ("upper-latin", UpperAlpha),
        ("lower-roman", LowerRoman),
        ("upper-roman", UpperRoman),
    ];
    let keyword = keywords
        .iter()
        .find(|(keyword, _)| name.eq_ignore_ascii_case(keyword));
    match keyword {
        Some((_, style)) => Some(*style),
        None => counter_style_name(&name).map(Named),
    }
}

impl crate::CounterStyle {
    /// The style's name in CSS.
    pub fn name(self) -> &'static str {
        match self {
            Self::Decimal => "decimal",
            Self::DecimalLeadingZero => "decimal-leading-zero",
            Self::LowerAlpha => "lower-alpha",
            Self::UpperAlpha => "upper-alpha",
            Self::LowerRoman => "lower-roman",
            Self::UpperRoman => "upper-roman",
            Self::Named(name) => name.as_str(),
        }
    }
}

impl crate::ComputedStyle {
    /// The `content` of the element's `::marker`, or `None` for `normal`.
    pub fn marker_content(&self) -> Option<&[crate::GeneratedContentItem]> {
        self.marker_content_list().map(Vec::as_slice)
    }

    #[doc(hidden)]
    pub fn marker_content_list(&self) -> Option<&Vec<crate::GeneratedContentItem>> {
        self.marker_style.as_deref()?.content.as_ref()
    }

    /// Whether the box is a list item with a marker (CSS Lists 3, section
    /// 3.2): the `content` of `::marker` decides, then `list-style-image` and
    /// `list-style-type`.
    pub fn has_list_marker(&self) -> bool {
        self.display == crate::Display::ListItem
            && match self.marker_content() {
                Some(items) => !items.is_empty(),
                None => {
                    self.list_style_type != crate::ListStyleType::None
                        || self.list_style_image.is_some()
                }
            }
    }
}

impl crate::ListStyleType {
    /// The counter style's name in CSS, or `None` for `none` and for a string.
    pub fn counter_style(self) -> Option<&'static str> {
        match self {
            Self::None | Self::String(_) => None,
            Self::Unknown(name) => Some(name.as_str()),
            keyword => KEYWORDS
                .iter()
                .find(|(_, value)| *value == keyword)
                .map(|(name, _)| *name),
        }
    }

    /// Serialize the computed marker type as CSS (CSS Lists 3 §3.1 and
    /// CSSOM §2.1, Common Serializing Idioms).
    pub fn to_css(self) -> String {
        match self {
            Self::String(text) => serialize_name(text.as_str(), true),
            Self::Unknown(name) => serialize_name(name.as_str(), false),
            keyword => KEYWORDS
                .iter()
                .find(|(_, value)| *value == keyword)
                .map(|(name, _)| (*name).to_owned())
                .expect("predefined list-style-type has a CSS keyword"),
        }
    }
}

fn serialize_name(value: &str, string: bool) -> String {
    use std::fmt::Write;

    let mut css = String::new();
    if string {
        css.push('"');
    }
    for (index, ch) in value.chars().enumerate() {
        match ch {
            '\0' => css.push('\u{fffd}'),
            '\u{1}'..='\u{1f}' | '\u{7f}' => write!(css, r"\{:x} ", ch as u32).unwrap(),
            '0'..='9' if !string && (index == 0 || index == 1 && value.starts_with('-')) => {
                write!(css, r"\{:x} ", ch as u32).unwrap();
            }
            '"' | '\\' if string => {
                css.push('\\');
                css.push(ch);
            }
            _ if string
                || ch == '_'
                || ch == '-' && value != "-"
                || ch.is_ascii_alphanumeric()
                || !ch.is_ascii() =>
            {
                css.push(ch)
            }
            _ => {
                css.push('\\');
                css.push(ch);
            }
        }
    }
    if string {
        css.push('"');
    }
    css
}

#[cfg(feature = "constructor-tokens")]
impl crate::constructor_tokens::ConstructorTokens for Name {
    fn constructor_tokens(
        &self,
        root: &proc_macro2::TokenStream,
    ) -> Result<proc_macro2::TokenStream, crate::constructor_tokens::Unsupported> {
        let text = self.0;
        Ok(quote::quote!(#root::counter_names::Name::new(#text)))
    }
}

#[cfg(test)]
mod tests {
    use crate::{parse_literal, ListStyleType, StyleProperty, StyleValue};

    #[test]
    fn list_style_type_serializes_keywords_names_and_strings() {
        for (input, css) in [
            ("DISC", "disc"),
            (r"\44 ISC", "disc"),
            ("Fancy-Count", "Fancy-Count"),
            (r"\31 st", r"\31 st"),
            (r"'A\22 B\a C'", r#""A\"B\a C""#),
        ] {
            let StyleValue::ListStyle(value) =
                parse_literal(StyleProperty::ListStyleType, input).unwrap()
            else {
                panic!("expected list style type");
            };
            assert_eq!(value.to_css(), css);
        }
    }

    #[test]
    fn a_list_takes_strings_and_unknown_names() {
        let parse = |input| match parse_literal(StyleProperty::ListStyleType, input) {
            Ok(StyleValue::ListStyle(value)) => Some(value),
            _ => None,
        };
        let Some(ListStyleType::String(text)) = parse("\"- \"") else {
            panic!("a string");
        };
        assert_eq!(text.as_str(), "- ");
        assert_eq!(parse("\"- \""), parse("'- '"));
        assert!(matches!(parse("foo"), Some(ListStyleType::Unknown(name)) if name.as_str() == "foo"));
        assert_eq!(parse("lower-greek"), Some(ListStyleType::LowerGreek));
        // A predefined name has one spelling (CSS Counter Styles 3, section 2).
        assert_eq!(
            parse("HEBREW").and_then(ListStyleType::counter_style),
            Some("hebrew")
        );
        assert_eq!(parse("foo bar"), None);
        assert_eq!(parse("12px"), None);
    }
}
