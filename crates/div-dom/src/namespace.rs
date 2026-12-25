//! Element and attribute namespaces, and the DOM Standard's name rules.
//!
//! The DOM Standard (section 1.4, "Namespaces") says which names an element
//! or an attribute may have and how a qualified name splits into a prefix
//! and a local name. The capture `tests/fidelity/fixtures/element-names-v1`
//! records that Chromium 147 follows these rules.

/// The namespace of an element.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum Namespace {
    /// HTML, the namespace of every element `createElement` makes.
    #[default]
    Html,
    /// SVG. Names keep their letter case, as in `clipPath`.
    Svg,
    /// MathML, by name only: Div has no MathML layout, and lays a MathML
    /// element out as an inline element.
    MathMl,
}

impl Namespace {
    /// The namespace's URI, as DOM `Element.namespaceURI` reports it.
    pub const fn uri(self) -> &'static str {
        match self {
            Self::Html => "http://www.w3.org/1999/xhtml",
            Self::Svg => "http://www.w3.org/2000/svg",
            Self::MathMl => "http://www.w3.org/1998/Math/MathML",
        }
    }
}

/// The namespace of an attribute. Almost every attribute has none.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum AttributeNamespace {
    /// No namespace, as `setAttribute` gives a new attribute.
    #[default]
    None,
    /// XLink, the namespace of `xlink:href`.
    XLink,
    /// XML, the namespace of `xml:lang` and `xml:space`.
    Xml,
}

impl AttributeNamespace {
    /// The namespace's URI, as DOM `Attr.namespaceURI` reports it.
    pub const fn uri(self) -> Option<&'static str> {
        match self {
            Self::None => None,
            Self::XLink => Some("http://www.w3.org/1999/xlink"),
            Self::Xml => Some("http://www.w3.org/XML/1998/namespace"),
        }
    }
}

/// Why a name was rejected, as the DOM exception Chromium throws for it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NameError {
    /// The name holds a character it may not (`InvalidCharacterError`).
    InvalidCharacter,
    /// The prefix does not go with the namespace (`NamespaceError`).
    Namespace,
}

/// Split an element's qualified name into its prefix and local name, as
/// `createElementNS` does.
pub fn element_name_parts(name: &str) -> Result<(Option<&str>, &str), NameError> {
    let (prefix, local) = split_qualified_name(name)?;
    if !is_valid_element_name(local) {
        return Err(NameError::InvalidCharacter);
    }
    check_prefix(name, prefix, false)?;
    Ok((prefix, local))
}

/// Split an attribute's qualified name into its prefix and local name, as
/// `setAttributeNS` does with `namespace`.
pub fn attribute_name_parts(
    namespace: AttributeNamespace,
    name: &str,
) -> Result<(Option<&str>, &str), NameError> {
    let (prefix, local) = split_qualified_name(name)?;
    if !is_valid_attribute_name(local) {
        return Err(NameError::InvalidCharacter);
    }
    if prefix.is_some() && namespace == AttributeNamespace::None {
        return Err(NameError::Namespace);
    }
    check_prefix(name, prefix, namespace == AttributeNamespace::Xml)?;
    Ok((prefix, local))
}

/// The prefix and local name of a qualified name. Like the DOM Standard's
/// strict split, this drops a second colon and what follows it.
fn split_qualified_name(name: &str) -> Result<(Option<&str>, &str), NameError> {
    let mut parts = name.split(':');
    let first = parts.next().unwrap_or_default();
    match parts.next() {
        None => Ok((None, first)),
        Some(local) if is_valid_prefix(first) => Ok((Some(first), local)),
        Some(_) => Err(NameError::InvalidCharacter),
    }
}

/// `xml` goes only with the XML namespace. `xmlns` goes only with the XMLNS
/// namespace, which neither [`Namespace`] nor [`AttributeNamespace`] has.
fn check_prefix(name: &str, prefix: Option<&str>, is_xml: bool) -> Result<(), NameError> {
    if name == "xmlns" || prefix == Some("xmlns") || (prefix == Some("xml") && !is_xml) {
        return Err(NameError::Namespace);
    }
    Ok(())
}

/// Whether `ch` ends a name everywhere: ASCII whitespace, NULL, `/` or `>`.
fn is_name_delimiter(ch: char) -> bool {
    matches!(ch, '\t' | '\n' | '\x0c' | '\r' | ' ' | '\0' | '/' | '>')
}

fn is_valid_prefix(prefix: &str) -> bool {
    !prefix.is_empty() && !prefix.contains(is_name_delimiter)
}

/// DOM's "valid attribute local name": at least one character, and no ASCII
/// whitespace, NULL, `/`, `=` or `>`.
fn is_valid_attribute_name(name: &str) -> bool {
    !name.is_empty() && !name.contains(|ch| is_name_delimiter(ch) || ch == '=')
}

/// DOM's "valid element local name", which `createElement` checks too:
/// - an ASCII letter, then anything but ASCII whitespace, NULL, `/` and `>`;
/// - or `:`, `_` or a non-ASCII character, then only ASCII alphanumerics,
///   `-`, `.`, `:`, `_` and non-ASCII characters.
pub fn is_valid_element_name(name: &str) -> bool {
    let mut chars = name.chars();
    let Some(first) = chars.next() else {
        return false;
    };
    if first.is_ascii_alphabetic() {
        !chars.any(is_name_delimiter)
    } else if matches!(first, ':' | '_') || !first.is_ascii() {
        chars.all(|ch| {
            ch.is_ascii_alphanumeric() || matches!(ch, '-' | '.' | ':' | '_') || !ch.is_ascii()
        })
    } else {
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_qualified_name_splits_at_its_first_colon() {
        assert_eq!(element_name_parts("clipPath"), Ok((None, "clipPath")));
        assert_eq!(element_name_parts("svg:g"), Ok((Some("svg"), "g")));
        assert_eq!(element_name_parts("a:b:c"), Ok((Some("a"), "b")));
        for name in ["", ":a", "a:", "a::b", "a b", "a:1"] {
            assert_eq!(element_name_parts(name), Err(NameError::InvalidCharacter));
        }
    }

    #[test]
    fn reserved_prefixes_need_their_namespace() {
        use AttributeNamespace::{None as Null, XLink, Xml};
        assert_eq!(element_name_parts("xml:a"), Err(NameError::Namespace));
        assert_eq!(attribute_name_parts(Xml, "xml:a"), Ok((Some("xml"), "a")));
        for (namespace, name) in [
            (XLink, "xml:a"),
            (Null, "a:b"),
            (Xml, "xmlns"),
            (Xml, "xmlns:a"),
        ] {
            assert_eq!(
                attribute_name_parts(namespace, name),
                Err(NameError::Namespace),
                "{name}"
            );
        }
    }
}
