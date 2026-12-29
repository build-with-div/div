//! HTML fragment serialization, as `outerHTML` gives it (WHATWG HTML,
//! "Serializing HTML fragments"): what a link or an image puts in a drag as
//! `text/html`.

use crate::{ElementTag, Engine, EngineError, NodeHandle};

/// Elements without an end tag or children in HTML.
pub(crate) const VOID: [&str; 18] = [
    "area", "base", "basefont", "bgsound", "br", "col", "embed", "frame", "hr", "img", "input",
    "keygen", "link", "meta", "param", "source", "track", "wbr",
];

/// Elements whose text is serialized as it is.
pub(crate) const RAW_TEXT: [&str; 8] = [
    "style",
    "script",
    "xmp",
    "iframe",
    "noembed",
    "noframes",
    "plaintext",
    "noscript",
];

/// Text escaped for an HTML text node, or for an attribute value when
/// `attribute` is set.
pub fn escape_html(text: &str, attribute: bool) -> String {
    let mut escaped = String::with_capacity(text.len());
    for character in text.chars() {
        match character {
            '&' => escaped.push_str("&amp;"),
            '\u{a0}' => escaped.push_str("&nbsp;"),
            '<' => escaped.push_str("&lt;"),
            '>' => escaped.push_str("&gt;"),
            '"' if attribute => escaped.push_str("&quot;"),
            _ => escaped.push(character),
        }
    }
    escaped
}

impl Engine {
    /// The element and what it holds as HTML, as `outerHTML`: a control has the
    /// `value` that its author gave it, not the one that was typed.
    pub fn outer_html(&self, handle: NodeHandle) -> Result<String, EngineError> {
        let mut html = String::new();
        self.serialize_node(handle, false, &mut html)?;
        Ok(html)
    }

    fn serialize_node(
        &self,
        handle: NodeHandle,
        raw: bool,
        html: &mut String,
    ) -> Result<(), EngineError> {
        if self.element_tag(handle)? == ElementTag::Text {
            let text = self.text_content(handle)?;
            html.push_str(&if raw { text } else { escape_html(&text, false) });
            return Ok(());
        }
        let Some(name) = self.local_name(handle)?.map(str::to_owned) else {
            return Ok(());
        };
        html.push('<');
        html.push_str(&name);
        for (attribute, value) in self.authored_attributes(handle)? {
            html.push(' ');
            html.push_str(&attribute);
            html.push_str("=\"");
            html.push_str(&escape_html(&value, true));
            html.push('"');
        }
        html.push('>');
        if VOID.contains(&name.as_str()) {
            return Ok(());
        }
        let raw = RAW_TEXT.contains(&name.as_str());
        for child in self.children(handle)? {
            self.serialize_node(child, raw, html)?;
        }
        html.push_str("</");
        html.push_str(&name);
        html.push('>');
        Ok(())
    }

    /// Whether `handle` drags without a `draggable` attribute: an image, or
    /// a link with an `href` (HTML "The draggable attribute").
    pub fn drags_by_default(&self, handle: NodeHandle) -> Result<bool, EngineError> {
        Ok(self.is_link(handle)
            || self.namespace(handle)? == Some(div_dom::Namespace::Html)
                && self.local_name(handle)? == Some("img"))
    }
}
