//! A reader of XML 1.0 documents, as far as an SVG file needs one: elements,
//! attributes, namespaces (Namespaces in XML 1.0), character data, CDATA
//! sections, and the entities a document type declares itself. Nothing is
//! ever loaded from outside the file.
//!
//! The text comes from anyone, so its nesting and the size its entities
//! expand to are limited.

use std::rc::Rc;

pub(super) const SVG: &str = "http://www.w3.org/2000/svg";
pub(super) const XLINK: &str = "http://www.w3.org/1999/xlink";
pub(super) const XML: &str = "http://www.w3.org/XML/1998/namespace";

/// How deep elements may nest.
pub(super) const MAX_DEPTH: usize = 256;
/// How deep an entity may refer to others.
const MAX_ENTITY_DEPTH: usize = 16;
/// How many bytes all entity references of a file may expand to.
const MAX_EXPANSION: usize = 1 << 20;

/// An attribute with its namespace, which is empty when it has no prefix.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Attribute {
    pub namespace: Rc<str>,
    pub prefix: Option<String>,
    pub name: String,
    pub value: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum Event {
    Start {
        namespace: Rc<str>,
        name: String,
        attributes: Vec<Attribute>,
    },
    Text(String),
    End,
}

/// Whether an XML document's root element is named `svg`, however damaged the
/// document is after that.
pub(crate) fn is_svg(text: &str) -> bool {
    let mut reader = Reader::new(text.strip_prefix('\u{feff}').unwrap_or(text));
    reader.prolog().is_ok()
        && reader.start_tag().is_ok()
        && matches!(reader.events.first(), Some(Event::Start { name, .. }) if name == "svg")
}

/// Read a whole document. An error says what is wrong with it.
pub(super) fn parse(text: &str) -> Result<Vec<Event>, String> {
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    // XML 1.0, section 2.11: every line break reads as one line feed.
    let text = if text.contains('\r') {
        std::borrow::Cow::Owned(text.replace("\r\n", "\n").replace('\r', "\n"))
    } else {
        std::borrow::Cow::Borrowed(text)
    };
    let mut reader = Reader::new(&text);
    reader.document()?;
    Ok(reader.events)
}

struct Reader<'a> {
    rest: &'a str,
    /// The general entities the document type declares, with their
    /// replacement text. The first declaration of a name counts.
    entities: Vec<(&'a str, String)>,
    expanded: usize,
    /// The prefixes in scope; the default namespace has an empty one.
    namespaces: Vec<(String, Rc<str>)>,
    /// The open elements: the qualified name, and how many namespaces were in
    /// scope before it.
    open: Vec<(&'a str, usize)>,
    events: Vec<Event>,
}

fn is_space(character: char) -> bool {
    matches!(character, ' ' | '\t' | '\n' | '\r')
}

/// XML 1.0, production 4.
fn is_name_start(character: char) -> bool {
    matches!(character,
        ':' | '_' | 'A'..='Z' | 'a'..='z'
        | '\u{c0}'..='\u{d6}' | '\u{d8}'..='\u{f6}' | '\u{f8}'..='\u{2ff}'
        | '\u{370}'..='\u{37d}' | '\u{37f}'..='\u{1fff}' | '\u{200c}'..='\u{200d}'
        | '\u{2070}'..='\u{218f}' | '\u{2c00}'..='\u{2fef}' | '\u{3001}'..='\u{d7ff}'
        | '\u{f900}'..='\u{fdcf}' | '\u{fdf0}'..='\u{fffd}' | '\u{10000}'..='\u{effff}')
}

/// XML 1.0, production 4a.
fn is_name(character: char) -> bool {
    is_name_start(character)
        || matches!(character,
            '-' | '.' | '0'..='9' | '\u{b7}' | '\u{300}'..='\u{36f}' | '\u{203f}'..='\u{2040}')
}

/// XML 1.0, production 2.
fn is_character(character: char) -> bool {
    matches!(character, '\t' | '\n' | '\r' | '\u{20}'..='\u{d7ff}')
        || matches!(character, '\u{e000}'..='\u{fffd}' | '\u{10000}'..='\u{10ffff}')
}

/// The prefix and the local part of a qualified name.
fn split_name(name: &str) -> Result<(Option<&str>, &str), String> {
    match name.split_once(':') {
        None => Ok((None, name)),
        Some((prefix, local))
            if !prefix.is_empty() && local.starts_with(is_name_start) && !local.contains(':') =>
        {
            Ok((Some(prefix), local))
        }
        Some(_) => Err(format!("`{name}` is not a qualified name")),
    }
}

impl<'a> Reader<'a> {
    fn new(text: &'a str) -> Self {
        Self {
            rest: text,
            entities: Vec::new(),
            expanded: 0,
            namespaces: vec![("xml".to_owned(), Rc::from(XML))],
            open: Vec::new(),
            events: Vec::new(),
        }
    }

    fn eat(&mut self, token: &str) -> bool {
        match self.rest.strip_prefix(token) {
            Some(rest) => {
                self.rest = rest;
                true
            }
            None => false,
        }
    }

    fn expect(&mut self, token: &str) -> Result<(), String> {
        if self.eat(token) {
            Ok(())
        } else {
            Err(format!("expected `{token}`"))
        }
    }

    /// Skip white space. Returns whether there was any.
    fn space(&mut self) -> bool {
        let rest = self.rest.trim_start_matches(is_space);
        let found = rest.len() != self.rest.len();
        self.rest = rest;
        found
    }

    fn until(&mut self, end: &str, what: &str) -> Result<&'a str, String> {
        let (text, rest) = self
            .rest
            .split_once(end)
            .ok_or_else(|| format!("{what} does not end"))?;
        self.rest = rest;
        Ok(text)
    }

    fn name(&mut self) -> Result<&'a str, String> {
        if !self.rest.starts_with(is_name_start) {
            return Err("expected a name".to_owned());
        }
        let end = self
            .rest
            .find(|character| !is_name(character))
            .unwrap_or(self.rest.len());
        let (name, rest) = self.rest.split_at(end);
        self.rest = rest;
        Ok(name)
    }

    fn quoted(&mut self) -> Result<&'a str, String> {
        let quote = if self.eat("\"") {
            "\""
        } else if self.eat("'") {
            "'"
        } else {
            return Err("expected a quoted value".to_owned());
        };
        self.until(quote, "a quoted value")
    }

    /// Everything before the root element, and its `<`.
    fn prolog(&mut self) -> Result<(), String> {
        if self.rest.starts_with("<?xml") && self.rest[5..].starts_with(is_space) {
            self.until("?>", "the XML declaration")?;
        }
        self.miscellaneous()?;
        if self.eat("<!DOCTYPE") {
            self.document_type()?;
            self.miscellaneous()?;
        }
        self.expect("<")
    }

    fn document(&mut self) -> Result<(), String> {
        self.prolog()?;
        self.start_tag()?;
        while !self.open.is_empty() {
            self.character_data()?;
            self.markup()?;
        }
        self.miscellaneous()?;
        if self.rest.is_empty() {
            Ok(())
        } else {
            Err("there is something after the root element".to_owned())
        }
    }

    /// White space, comments and processing instructions.
    fn miscellaneous(&mut self) -> Result<(), String> {
        loop {
            self.space();
            if self.rest.starts_with("<!--") {
                self.comment()?;
            } else if self.eat("<?") {
                self.until("?>", "a processing instruction")?;
            } else {
                return Ok(());
            }
        }
    }

    fn comment(&mut self) -> Result<(), String> {
        self.expect("<!--")?;
        self.until("--", "a comment")?;
        if self.eat(">") {
            Ok(())
        } else {
            Err("a comment has `--` in it".to_owned())
        }
    }

    fn document_type(&mut self) -> Result<(), String> {
        self.space();
        self.name()?;
        self.space();
        self.external_id()?;
        if self.eat("[") {
            self.internal_subset()?;
            self.space();
        }
        self.expect(">")
    }

    /// `SYSTEM` or `PUBLIC` with its identifiers, which are never loaded.
    fn external_id(&mut self) -> Result<bool, String> {
        let identifiers = if self.eat("PUBLIC") {
            2
        } else if self.eat("SYSTEM") {
            1
        } else {
            return Ok(false);
        };
        for _ in 0..identifiers {
            self.space();
            self.quoted()?;
        }
        self.space();
        Ok(true)
    }

    fn internal_subset(&mut self) -> Result<(), String> {
        loop {
            self.miscellaneous()?;
            if self.eat("]") {
                return Ok(());
            }
            if self.eat("%") {
                self.until(";", "a parameter entity")?;
            } else if self.eat("<!ENTITY") {
                self.entity_declaration()?;
            } else if self.eat("<!") {
                // Element, attribute list and notation declarations.
                while !self.eat(">") {
                    if self.rest.starts_with(['"', '\'']) {
                        self.quoted()?;
                    } else {
                        let mut characters = self.rest.chars();
                        if characters.next().is_none() {
                            return Err("a declaration does not end".to_owned());
                        }
                        self.rest = characters.as_str();
                    }
                }
            } else {
                return Err("the document type does not end".to_owned());
            }
        }
    }

    fn entity_declaration(&mut self) -> Result<(), String> {
        self.space();
        let is_parameter = self.eat("%");
        self.space();
        let name = self.name()?;
        self.space();
        if self.external_id()? {
            if self.eat("NDATA") {
                self.space();
                self.name()?;
            }
        } else {
            let value = character_references(self.quoted()?)?;
            if !is_parameter && !self.entities.iter().any(|(known, _)| *known == name) {
                self.entities.push((name, value));
            }
        }
        self.space();
        self.expect(">")
    }

    /// What starts with `<` in the content of an element.
    fn markup(&mut self) -> Result<(), String> {
        if self.rest.starts_with("<!--") {
            self.comment()
        } else if self.eat("<![CDATA[") {
            let text = self.until("]]>", "a CDATA section")?;
            if !text.chars().all(is_character) {
                return Err("a character is not allowed in XML".to_owned());
            }
            self.events.push(Event::Text(text.to_owned()));
            Ok(())
        } else if self.eat("<?") {
            self.until("?>", "a processing instruction").map(|_| ())
        } else if self.eat("</") {
            let name = self.name()?;
            self.space();
            self.expect(">")?;
            match self.open.last() {
                Some((open, _)) if *open == name => {
                    self.close();
                    Ok(())
                }
                _ => Err(format!("`</{name}>` closes no element")),
            }
        } else {
            self.expect("<")?;
            self.start_tag()
        }
    }

    fn close(&mut self) {
        if let Some((_, namespaces)) = self.open.pop() {
            self.namespaces.truncate(namespaces);
        }
        self.events.push(Event::End);
    }

    fn start_tag(&mut self) -> Result<(), String> {
        let name = self.name()?;
        if self.open.len() >= MAX_DEPTH {
            return Err("the elements nest too deep".to_owned());
        }
        self.open.push((name, self.namespaces.len()));
        let mut written: Vec<(&str, String)> = Vec::new();
        let is_empty = loop {
            let separated = self.space();
            if self.eat("/>") {
                break true;
            }
            if self.eat(">") {
                break false;
            }
            if !separated {
                return Err(format!("`<{name}` has something unexpected in it"));
            }
            let attribute = self.name()?;
            self.space();
            self.expect("=")?;
            self.space();
            let value = self.quoted()?;
            if value.contains('<') {
                return Err(format!("the value of `{attribute}` has `<` in it"));
            }
            if written.iter().any(|(known, _)| *known == attribute) {
                return Err(format!("`{attribute}` is there twice"));
            }
            // XML 1.0, section 3.3.3: white space reads as spaces, unless a
            // character reference wrote it.
            let mut text = String::new();
            self.expand(value, true, 0, &mut text)?;
            written.push((attribute, text));
        };
        for (attribute, value) in &written {
            let prefix = match attribute.strip_prefix("xmlns") {
                Some("") => "",
                Some(prefixed) if prefixed.starts_with(':') => &prefixed[1..],
                _ => continue,
            };
            self.namespaces
                .push((prefix.to_owned(), Rc::from(value.as_str())));
        }
        let (prefix, local) = split_name(name)?;
        let namespace = self.namespace(prefix.unwrap_or(""))?;
        let mut attributes: Vec<Attribute> = Vec::with_capacity(written.len());
        for (attribute, value) in written {
            if attribute == "xmlns" || attribute.starts_with("xmlns:") {
                continue;
            }
            let (prefix, local) = split_name(attribute)?;
            let namespace = match prefix {
                Some(prefix) => self.namespace(prefix)?,
                None => Rc::from(""),
            };
            if attributes
                .iter()
                .any(|known| known.name == local && known.namespace == namespace)
            {
                return Err(format!("`{attribute}` is there twice"));
            }
            attributes.push(Attribute {
                namespace,
                prefix: prefix.map(str::to_owned),
                name: local.to_owned(),
                value,
            });
        }
        self.events.push(Event::Start {
            namespace,
            name: local.to_owned(),
            attributes,
        });
        if is_empty {
            self.close();
        }
        Ok(())
    }

    fn namespace(&self, prefix: &str) -> Result<Rc<str>, String> {
        match self
            .namespaces
            .iter()
            .rev()
            .find(|(known, _)| known == prefix)
        {
            Some((_, namespace)) => Ok(namespace.clone()),
            None if prefix.is_empty() => Ok(Rc::from("")),
            None => Err(format!("the prefix `{prefix}` has no namespace")),
        }
    }

    fn character_data(&mut self) -> Result<(), String> {
        let end = self
            .rest
            .find('<')
            .ok_or_else(|| "an element does not end".to_owned())?;
        let (text, rest) = self.rest.split_at(end);
        self.rest = rest;
        if text.contains("]]>") {
            return Err("`]]>` is outside a CDATA section".to_owned());
        }
        if !text.is_empty() {
            let mut expanded = String::new();
            self.expand(text, false, 0, &mut expanded)?;
            self.events.push(Event::Text(expanded));
        }
        Ok(())
    }

    /// Append `text` with its references replaced.
    fn expand(
        &mut self,
        text: &str,
        is_attribute: bool,
        depth: usize,
        output: &mut String,
    ) -> Result<(), String> {
        if depth > MAX_ENTITY_DEPTH {
            return Err("an entity refers to itself".to_owned());
        }
        let mut rest = text;
        while !rest.is_empty() {
            let end = rest.find('&').unwrap_or(rest.len());
            for character in rest[..end].chars() {
                if !is_character(character) {
                    return Err("a character is not allowed in XML".to_owned());
                }
                output.push(if is_attribute && is_space(character) {
                    ' '
                } else {
                    character
                });
            }
            rest = &rest[end..];
            let Some(reference) = rest.strip_prefix('&') else {
                break;
            };
            let (name, after) = reference
                .split_once(';')
                .ok_or("a `&` starts no reference")?;
            rest = after;
            if let Some(number) = name.strip_prefix('#') {
                output.push(numbered_character(number)?);
                continue;
            }
            output.push(match name {
                "amp" => '&',
                "lt" => '<',
                "gt" => '>',
                "quot" => '"',
                "apos" => '\'',
                _ => {
                    let value = self
                        .entities
                        .iter()
                        .find(|(known, _)| *known == name)
                        .map(|(_, value)| value.clone())
                        .ok_or_else(|| format!("the entity `{name}` is not declared"))?;
                    if value.contains('<') {
                        return Err(format!("the entity `{name}` has markup in it"));
                    }
                    self.expanded += value.len();
                    if self.expanded > MAX_EXPANSION {
                        return Err("the entities are too large".to_owned());
                    }
                    self.expand(&value, is_attribute, depth + 1, output)?;
                    continue;
                }
            });
        }
        Ok(())
    }
}

/// The character `&#number;` writes.
fn numbered_character(number: &str) -> Result<char, String> {
    let (digits, radix) = match number.strip_prefix('x') {
        Some(digits) => (digits, 16),
        None => (number, 10),
    };
    digits
        .bytes()
        .all(|byte| byte.is_ascii_hexdigit())
        .then(|| u32::from_str_radix(digits, radix).ok())
        .flatten()
        .and_then(char::from_u32)
        .filter(|character| is_character(*character))
        .ok_or_else(|| format!("`&#{number};` is no character"))
}

/// Replace the character references in an entity's value. The entities it
/// refers to are replaced where it is used (XML 1.0, section 4.4).
fn character_references(value: &str) -> Result<String, String> {
    let mut output = String::with_capacity(value.len());
    let mut rest = value;
    while let Some((before, after)) = rest.split_once("&#") {
        output.push_str(before);
        let (number, after) = after.split_once(';').ok_or("a `&` starts no reference")?;
        output.push(numbered_character(number)?);
        rest = after;
    }
    output.push_str(rest);
    Ok(output)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn start<'e>(events: &'e [Event], wanted: &str) -> (&'e str, &'e [Attribute]) {
        events
            .iter()
            .find_map(|event| match event {
                Event::Start {
                    namespace,
                    name,
                    attributes,
                } if name == wanted => Some((&**namespace, attributes.as_slice())),
                _ => None,
            })
            .unwrap()
    }

    /// Namespaces in XML 1.0, sections 5 and 6; XML 1.0, sections 2.7, 3.3.3
    /// and 4.4.
    #[test]
    fn a_document_gives_its_elements_and_text() {
        let events = parse(
            "\u{feff}<?xml version='1.0'?>\r\n<!-- logo --><!DOCTYPE svg PUBLIC \"a\" \"b\" [\n\
             <!ENTITY ns 'http://www.w3.org/2000/svg'> <!ELEMENT svg (#PCDATA)>\n\
             <!ENTITY word 'a&#38;amp;&more;'> <!ENTITY more 'z'> ]>\n\
             <svg xmlns='&ns;' xmlns:l='http://www.w3.org/1999/xlink'>\
             <a l:href='#x' title='1\t2&#9;3 &lt;'/>\
             <s:b xmlns:s='urn:s'>&word;<![CDATA[<&>]]></s:b></svg><?end?>\n",
        )
        .unwrap();
        assert_eq!(start(&events, "svg"), (SVG, &[][..]));
        let (namespace, attributes) = start(&events, "a");
        assert_eq!(namespace, SVG);
        assert_eq!(
            (&*attributes[0].namespace, attributes[0].name.as_str()),
            (XLINK, "href")
        );
        assert_eq!(attributes[1].value, "1 2\t3 <");
        assert_eq!(start(&events, "b").0, "urn:s");
        let text: Vec<_> = events
            .iter()
            .filter_map(|event| match event {
                Event::Text(text) => Some(text.as_str()),
                _ => None,
            })
            .collect();
        assert_eq!(text, ["a&z", "<&>"]);
        let ends = events.iter().filter(|event| **event == Event::End).count();
        assert_eq!(ends, 3);
    }

    #[test]
    fn a_document_that_is_not_well_formed_is_refused() {
        for text in [
            "",
            "text",
            "<a>",
            "<a></b>",
            "<a b=c/>",
            "<a b='1' b='2'/>",
            "<a b='1'c='2'/>",
            "<a b='<'/>",
            "<a/><b/>",
            "<a>&unknown;</a>",
            "<a>&</a>",
            "<a>&#0;</a>",
            "<a>&#+65;</a>",
            "<a>]]></a>",
            "<p:a/>",
            "<a><!-- -- --></a>",
            "<!DOCTYPE a [<!ENTITY b '&b;'>]><a>&b;</a>",
        ] {
            assert!(parse(text).is_err(), "{text}");
        }
        let nested = "<a>".repeat(MAX_DEPTH + 1) + &"</a>".repeat(MAX_DEPTH + 1);
        assert!(parse(&nested).is_err());
        let mut bomb = String::from("<!DOCTYPE a [<!ENTITY e0 'aaaaaaaaaaaaaaaa'>");
        for level in 1..12 {
            let previous = format!("&e{};", level - 1).repeat(16);
            bomb.push_str(&format!("<!ENTITY e{level} '{previous}'>"));
        }
        bomb.push_str("]><a>&e11;</a>");
        assert!(parse(&bomb).is_err());
    }
}
