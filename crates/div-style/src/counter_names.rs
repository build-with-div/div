//! Texts of `list-style-type`: a marker string or a counter style's name.
//!
//! Style values are copied often and compared often, so a text is kept once
//! for the whole program and stands for itself by its address.

use std::collections::HashSet;
use std::sync::{LazyLock, Mutex};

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
    // The words every property takes are no names (CSS Values 4, section
    // 4.2). The styles of CSS Counter Styles 3 that Div doesn't have yet stay
    // invalid, so that a sheet's author is told.
    let reserved = [
        "initial",
        "inherit",
        "unset",
        "revert",
        "revert-layer",
        "default",
    ];
    let missing = [
        "arabic-indic",
        "armenian",
        "bengali",
        "cambodian",
        "cjk-decimal",
        "cjk-earthly-branch",
        "cjk-heavenly-stem",
        "cjk-ideographic",
        "devanagari",
        "ethiopic-numeric",
        "georgian",
        "gujarati",
        "gurmukhi",
        "hebrew",
        "hiragana",
        "hiragana-iroha",
        "japanese-formal",
        "japanese-informal",
        "kannada",
        "katakana",
        "katakana-iroha",
        "khmer",
        "korean-hangul-formal",
        "korean-hanja-formal",
        "korean-hanja-informal",
        "lao",
        "lower-armenian",
        "malayalam",
        "mongolian",
        "myanmar",
        "oriya",
        "persian",
        "simp-chinese-formal",
        "simp-chinese-informal",
        "tamil",
        "telugu",
        "thai",
        "tibetan",
        "trad-chinese-formal",
        "trad-chinese-informal",
        "upper-armenian",
    ];
    (!reserved.iter().any(is) && !missing.iter().any(is))
        .then(|| crate::ListStyleType::Unknown(Name::new(&name)))
}

impl crate::ListStyleType {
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
        assert!(
            matches!(parse("foo"), Some(ListStyleType::Unknown(name)) if name.as_str() == "foo")
        );
        assert_eq!(parse("lower-greek"), Some(ListStyleType::LowerGreek));
        assert_eq!(parse("hebrew"), None);
        assert_eq!(parse("foo bar"), None);
        assert_eq!(parse("12px"), None);
    }
}
