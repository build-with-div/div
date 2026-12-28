//! The `page` property (CSS Paged Media 3, section 9.1).
//!
//! `auto` gives an element the page of its parent, so what a box uses comes
//! down the tree by itself, and there is nothing else to a value than a name.
//! A declaration is therefore kept with the custom properties. Its name there
//! is `page`, which can't meet a custom property's: that starts with `--`.

use super::{CustomDeclaration, CustomPropertyName, UnparsedValue};
use crate::css_tokens::{component_values, ComponentValue};
use crate::{ComputedStyle, CssWideKeyword, LiteralError};

const PAGE: &str = "page";

/// Whether a declaration of `name` is kept as text: a custom property's, or
/// one of `page`.
#[doc(hidden)]
pub fn is_text_declaration(name: &str) -> bool {
    name.starts_with("--") || name.eq_ignore_ascii_case(PAGE)
}

/// Read `name: value` when it [is kept as text](is_text_declaration).
/// `value` has no `!important`.
#[doc(hidden)]
pub fn text_declaration(
    name: &str,
    value: &str,
) -> Option<Result<(CustomPropertyName, UnparsedValue), LiteralError>> {
    if !is_text_declaration(name) {
        return None;
    }
    if name.starts_with("--") {
        return Some(CustomPropertyName::new(name).and_then(|name| {
            UnparsedValue::parse(value)
                .map(|value| (name.clone(), value))
                .map_err(|error| LiteralError(format!("`{name}`: {}", error.0)))
        }));
    }
    Some(UnparsedValue::parse(value).and_then(|parsed| {
        let is_valid = parsed.has_references()
            || parsed.wide_keyword().is_some()
            || page_value(value).is_some();
        if !is_valid {
            return Err(LiteralError(format!(
                "`page: {value}`: expected `auto` or one name"
            )));
        }
        Ok((CustomPropertyName::from_checked(PAGE), parsed))
    }))
}

/// `auto | <custom-ident>`: the name, and `Some(None)` for `auto`.
fn page_value(text: &str) -> Option<Option<String>> {
    let values = component_values(text.trim());
    let [ComponentValue::Token(_)] = values.as_slice() else {
        return None;
    };
    let name = values[0].ident()?;
    if name.eq_ignore_ascii_case("auto") {
        return Some(None);
    }
    let reserved = name.eq_ignore_ascii_case("default") || CssWideKeyword::from_css(name).is_some();
    (!reserved).then(|| Some(name.to_owned()))
}

impl CustomDeclaration {
    /// Whether this declares the `page` property and no custom property.
    #[doc(hidden)]
    pub fn is_page(&self) -> bool {
        self.name().as_str() == PAGE
    }
}

impl ComputedStyle {
    /// The name of the pages the element is on when the document is printed,
    /// from its own `page` property or that of an element around it. `None`
    /// is `auto` all the way up.
    pub fn page_name(&self) -> Option<String> {
        page_value(self.custom_property(PAGE)?)?
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(value: &str) -> bool {
        text_declaration("PAGE", value).unwrap().is_ok()
    }

    /// CSS Paged Media 3, section 9.1: `auto | <custom-ident>`.
    #[test]
    fn a_page_is_auto_or_one_name() {
        for value in ["auto", "Cover", "inherit", "unset", "var(--kind, a)", r"\63over"] {
            assert!(read(value), "{value}");
        }
        for value in ["", "a b", "1", "1a", "'a'", "default", "a()", "a, b", "10px"] {
            assert!(!read(value), "{value}");
        }
        assert_eq!(page_value(r"\63over"), Some(Some("cover".into())));
        assert_eq!(page_value("AUTO"), Some(None));
        assert!(text_declaration("pages", "a").is_none());
        assert!(text_declaration("--page", "a b").unwrap().is_ok());
    }
}
