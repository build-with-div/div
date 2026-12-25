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

/// `list-style-type` as a string or as a name that no counter style has.
pub(crate) fn list_style_type(input: &str) -> Option<crate::ListStyleType> {
    let parts = crate::shorthand::parts(input);
    let [part] = parts.as_slice() else {
        return None;
    };
    if part.is_string() {
        return Some(crate::ListStyleType::String(Name::new(&part.decoded())));
    }
    let is = |name: &&str| part.is(name);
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
    let name = part.is_ident() && !reserved.iter().any(is) && !missing.iter().any(is);
    name.then(|| crate::ListStyleType::Unknown(Name::new(part.text)))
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
