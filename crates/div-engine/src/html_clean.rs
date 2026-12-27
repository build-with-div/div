//! HTML from outside the app as a small tree that is safe to put in a
//! document: what a paste or a drop of `text/html` inserts.
//!
//! The tree keeps the structure, the inline styles and the links of the
//! source. It never holds a script, an event attribute, or anything that
//! makes the document load something from outside itself. The lists below say
//! what goes. Elements without an entry stay, as Chromium keeps them.

use crate::escape_html;
use crate::html_serialize::{RAW_TEXT, VOID};
use crate::html_tokens::is_space;
use crate::html_tree::{parse, Kind, Tree, ROOT};

/// Elements nested deeper than this go, and what they hold stays. Layout uses
/// up to 50 kB of the stack for each block inside another in a debug build,
/// and a program usually has 8 MB.
const DEEPEST_KEPT: usize = 60;

/// A node of parsed HTML that is in no document.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HtmlNode {
    /// An element.
    Element {
        /// The local name, ASCII-lowercase.
        name: String,
        /// Names and values, in source order.
        attributes: Vec<(String, String)>,
        /// What it holds.
        children: Vec<HtmlNode>,
    },
    /// Text, with its character references replaced.
    Text(String),
}

impl HtmlNode {
    /// The element's name, or `None` for text.
    pub fn name(&self) -> Option<&str> {
        match self {
            Self::Element { name, .. } => Some(name),
            Self::Text(_) => None,
        }
    }

    /// The value of an attribute of this element.
    pub fn attribute(&self, wanted: &str) -> Option<&str> {
        match self {
            Self::Element { attributes, .. } => attributes
                .iter()
                .find(|(name, _)| name == wanted)
                .map(|(_, value)| value.as_str()),
            Self::Text(_) => None,
        }
    }

    /// The nodes this element holds; none for text.
    pub fn children(&self) -> &[HtmlNode] {
        match self {
            Self::Element { children, .. } => children,
            Self::Text(_) => &[],
        }
    }

    /// All the text in this node, as the web's `textContent`.
    pub fn text_content(&self) -> String {
        match self {
            Self::Text(text) => text.clone(),
            Self::Element { children, .. } => children.iter().map(Self::text_content).collect(),
        }
    }

    /// This node as HTML, as the web's `outerHTML`.
    pub fn to_html(&self) -> String {
        let mut html = String::new();
        self.write(false, &mut html);
        html
    }

    fn write(&self, raw: bool, html: &mut String) {
        match self {
            Self::Text(text) if raw => html.push_str(text),
            Self::Text(text) => html.push_str(&escape_html(text, false)),
            Self::Element {
                name,
                attributes,
                children,
            } => {
                html.push('<');
                html.push_str(name);
                for (attribute, value) in attributes {
                    html.push(' ');
                    html.push_str(attribute);
                    html.push_str("=\"");
                    html.push_str(&escape_html(value, true));
                    html.push('"');
                }
                html.push('>');
                if VOID.contains(&name.as_str()) {
                    return;
                }
                let raw = RAW_TEXT.contains(&name.as_str());
                for child in children {
                    child.write(raw, html);
                }
                html.push_str("</");
                html.push_str(name);
                html.push('>');
            }
        }
    }
}

/// Nodes as HTML, one after the other.
pub fn html_of(nodes: &[HtmlNode]) -> String {
    nodes.iter().map(HtmlNode::to_html).collect()
}

/// Parse HTML as the contents of a `body`, comments aside. Nothing is cleaned:
/// use [`parse_clean_html`] for HTML that goes into a document.
pub fn parse_html(html: &str) -> Vec<HtmlNode> {
    fn nodes(tree: &Tree, node: usize) -> Vec<HtmlNode> {
        let children = tree.nodes[node].children.iter();
        children
            .filter_map(|&child| match &tree.nodes[child].kind {
                Kind::Text(text) => Some(HtmlNode::Text(text.clone())),
                Kind::Element { name, attributes } => Some(HtmlNode::Element {
                    name: name.clone(),
                    attributes: attributes.clone(),
                    children: nodes(tree, child),
                }),
                Kind::Root | Kind::Comment(_) => None,
            })
            .collect()
    }
    nodes(&parse(html), ROOT)
}

/// Parse HTML from outside the app and keep only what is safe: no scripts, no
/// event attributes and nothing that loads. When the HTML marks a fragment
/// with `<!--StartFragment-->` and `<!--EndFragment-->`, as clipboards do,
/// only the fragment is kept, with the list or table around it that it needs.
pub fn parse_clean_html(html: &str) -> Vec<HtmlNode> {
    let tree = parse(html);
    let mut nodes = Vec::new();
    let fragment = Fragment::of(&tree);
    collect(&tree, ROOT, &fragment, 0, &mut nodes);
    nodes
}

/// [`parse_clean_html`] written as HTML again.
pub fn clean_html(html: &str) -> String {
    html_of(&parse_clean_html(html))
}

/// Which nodes are between the fragment's comments, in document order.
struct Fragment {
    order: Vec<usize>,
    start: Option<usize>,
    end: usize,
}

impl Fragment {
    fn of(tree: &Tree) -> Self {
        let mut fragment = Self {
            order: vec![0; tree.nodes.len()],
            start: None,
            end: usize::MAX,
        };
        let mut pending = vec![ROOT];
        let mut count = 0;
        while let Some(node) = pending.pop() {
            count += 1;
            fragment.order[node] = count;
            if let Kind::Comment(text) = &tree.nodes[node].kind {
                match text.trim() {
                    "StartFragment" if fragment.start.is_none() => fragment.start = Some(count),
                    "EndFragment" => fragment.end = count,
                    _ => {}
                }
            }
            pending.extend(tree.nodes[node].children.iter().rev());
        }
        if fragment.start.is_some_and(|start| fragment.end < start) {
            fragment.end = usize::MAX;
        }
        if fragment.start.is_none() {
            // An end alone marks nothing.
            fragment.end = usize::MAX;
        }
        fragment
    }

    fn holds(&self, node: usize) -> bool {
        let order = self.order[node];
        order > self.start.unwrap_or(0) && order < self.end
    }
}

fn collect(tree: &Tree, node: usize, fragment: &Fragment, depth: usize, out: &mut Vec<HtmlNode>) {
    let inside = fragment.holds(node);
    let (name, attributes) = match &tree.nodes[node].kind {
        Kind::Text(text) => {
            if inside {
                push_text(out, text);
            }
            return;
        }
        Kind::Comment(_) => return,
        Kind::Root => ("", &[][..]),
        Kind::Element { name, attributes } => (name.as_str(), attributes.as_slice()),
    };
    if is_dropped(name) {
        return;
    }
    let can_stay = node != ROOT
        && depth < DEEPEST_KEPT
        && !is_unwrapped(name)
        && is_element_name(name)
        && (inside || can_enclose(name));
    let mut children = Vec::new();
    for &child in &tree.nodes[node].children {
        let depth = depth + usize::from(can_stay);
        collect(tree, child, fragment, depth, &mut children);
    }
    let kept = can_stay && (inside || encloses(name, &children));
    if !kept {
        for child in children {
            match child {
                HtmlNode::Text(text) => push_text(out, &text),
                element => out.push(element),
            }
        }
        return;
    }
    let attributes = clean_attributes(name, attributes);
    // Text that is markup in another place of a page is written as text.
    let name = match name {
        "xmp" | "plaintext" => "pre",
        name => name,
    };
    if name == "img"
        && !attributes
            .iter()
            .any(|(name, value)| name == "src" || name == "alt" && !value.is_empty())
    {
        // A picture from outside with no text in its place shows nothing.
        return;
    }
    out.push(HtmlNode::Element {
        name: name.to_owned(),
        attributes,
        children,
    });
}

fn push_text(out: &mut Vec<HtmlNode>, text: &str) {
    if let Some(HtmlNode::Text(last)) = out.last_mut() {
        last.push_str(text);
    } else {
        out.push(HtmlNode::Text(text.to_owned()));
    }
}

/// Whether [`encloses`] can be true for an element of this name.
fn can_enclose(name: &str) -> bool {
    is_text_format(name)
        || matches!(
            name,
            "ul" | "ol"
                | "menu"
                | "dl"
                | "tr"
                | "tbody"
                | "thead"
                | "tfoot"
                | "table"
                | "colgroup"
        )
}

fn is_text_format(name: &str) -> bool {
    matches!(
        name,
        "a" | "b"
            | "code"
            | "del"
            | "em"
            | "font"
            | "i"
            | "ins"
            | "mark"
            | "s"
            | "small"
            | "strike"
            | "strong"
            | "sub"
            | "sup"
            | "tt"
            | "u"
    )
}

/// Whether an element that starts before the fragment stays around it: the
/// format of its text, and the list or table its items or cells are in.
fn encloses(name: &str, children: &[HtmlNode]) -> bool {
    let holds = |names: &[&str]| {
        children
            .iter()
            .filter_map(HtmlNode::name)
            .any(|child| names.contains(&child))
    };
    match name {
        _ if is_text_format(name) => !children.is_empty(),
        "ul" | "ol" | "menu" => holds(&["li"]),
        "dl" => holds(&["dt", "dd"]),
        "tr" => holds(&["td", "th"]),
        "tbody" | "thead" | "tfoot" => holds(&["tr"]),
        "table" => holds(&[
            "tr", "tbody", "thead", "tfoot", "caption", "col", "colgroup",
        ]),
        "colgroup" => holds(&["col"]),
        _ => false,
    }
}

/// Elements that go with everything in them: scripts, styles for a whole
/// page, embedded documents and media, and what has no place in a body.
fn is_dropped(name: &str) -> bool {
    matches!(
        name,
        "applet"
            | "area"
            | "audio"
            | "base"
            | "basefont"
            | "bgsound"
            | "canvas"
            | "datalist"
            | "embed"
            | "frame"
            | "frameset"
            | "iframe"
            | "link"
            | "math"
            | "meta"
            | "noembed"
            | "noframes"
            | "noscript"
            | "param"
            | "script"
            | "source"
            | "style"
            | "svg"
            | "template"
            | "title"
            | "track"
            | "video"
    )
}

/// Elements that go and leave what they hold: a form would send the user's
/// data, an object shows what it holds when it loads nothing, and Office's own
/// elements mean nothing here.
fn is_unwrapped(name: &str) -> bool {
    matches!(name, "form" | "map" | "object" | "picture") || name.contains(':')
}

/// Names an element can have after a cleaning: the serialized HTML must read
/// back as the same tree.
fn is_element_name(name: &str) -> bool {
    name.starts_with(|first: char| first.is_ascii_lowercase())
        && name
            .chars()
            .all(|character| character.is_alphanumeric() || matches!(character, '-' | '_' | '.'))
}

/// The most attributes an element keeps. The document looks through all of
/// them for each one it sets.
const MOST_ATTRIBUTES: usize = 200;

fn clean_attributes(element: &str, attributes: &[(String, String)]) -> Vec<(String, String)> {
    attributes
        .iter()
        .filter_map(|(name, value)| {
            let value = match name.as_str() {
                "href" if element == "a" => is_safe_link(value).then(|| value.clone()),
                "src" if element == "img" => is_embedded_picture(value).then(|| value.clone()),
                "cite" => is_safe_link(value).then(|| value.clone()),
                "style" => Some(clean_style(value)).filter(|style| !style.is_empty()),
                _ if is_dropped_attribute(name) => None,
                _ => Some(value.clone()),
            }?;
            Some((name.clone(), value))
        })
        .take(MOST_ATTRIBUTES)
        .collect()
}

/// Attributes that run a script, load, send, move the focus or act on other
/// elements of the app, and names that would not read back.
fn is_dropped_attribute(name: &str) -> bool {
    name.starts_with("on")
        // Div's own marks of the focus and the selection.
        || name.starts_with("data-divui-")
        || !name.starts_with(|first: char| first.is_ascii_lowercase())
        || !name
            .chars()
            .all(|character| character.is_ascii_alphanumeric() || matches!(character, '-' | '_'))
        || matches!(
            name,
            "action"
                | "archive"
                | "attributionsrc"
                | "autofocus"
                | "background"
                | "classid"
                | "code"
                | "codebase"
                | "command"
                | "commandfor"
                | "data"
                | "dynsrc"
                | "form"
                | "formaction"
                | "href"
                | "imagesrcset"
                | "interestfor"
                | "is"
                | "longdesc"
                | "lowsrc"
                | "manifest"
                | "nonce"
                | "ping"
                | "popover"
                | "popovertarget"
                | "popovertargetaction"
                | "poster"
                | "profile"
                | "src"
                | "srcdoc"
                | "srcset"
                | "usemap"
        )
}

/// The scheme of a URL, ASCII-lowercase, as the URL Standard's parser reads
/// it: white space at the front, tabs and line breaks don't count.
fn scheme(url: &str) -> Option<String> {
    let url: String = url
        .trim_start_matches(|character: char| character <= ' ')
        .chars()
        .filter(|character| !matches!(character, '\t' | '\n' | '\r'))
        .collect();
    let (scheme, _) = url.split_once(':')?;
    let mut characters = scheme.chars();
    (characters.next()?.is_ascii_alphabetic()
        && characters.all(|character| {
            character.is_ascii_alphanumeric() || matches!(character, '+' | '-' | '.')
        }))
    .then(|| scheme.to_ascii_lowercase())
}

/// Whether following a link does no more than open a page, a mail or a call.
fn is_safe_link(url: &str) -> bool {
    scheme(url).is_none_or(|scheme| {
        matches!(
            scheme.as_str(),
            "http" | "https" | "mailto" | "tel" | "sms" | "ftp"
        )
    })
}

/// Whether a picture's source holds the picture itself.
fn is_embedded_picture(url: &str) -> bool {
    if scheme(url).as_deref() != Some("data") {
        return false;
    }
    let Some((_, data)) = url.split_once(':') else {
        return false;
    };
    let kind = data
        .split([';', ','])
        .next()
        .unwrap_or_default()
        .trim()
        .to_ascii_lowercase();
    matches!(
        kind.as_str(),
        "image/png"
            | "image/jpeg"
            | "image/jpg"
            | "image/gif"
            | "image/webp"
            | "image/avif"
            | "image/bmp"
            | "image/x-icon"
    )
}

/// The declarations of a `style` attribute that load nothing, without the
/// notes office programs leave for themselves.
fn clean_style(style: &str) -> String {
    let mut kept = String::new();
    for declaration in split_declarations(style) {
        let declaration = declaration.trim();
        if declaration.is_empty() || loads(declaration) {
            continue;
        }
        let name = declaration.split(':').next().unwrap_or_default().trim();
        if name.len() >= 4 && name.is_char_boundary(4) && name[..4].eq_ignore_ascii_case("mso-") {
            continue;
        }
        if !kept.is_empty() {
            kept.push(' ');
        }
        kept.push_str(declaration);
        kept.push(';');
    }
    kept
}

/// Split a declaration list at the semicolons outside strings, brackets,
/// comments and escapes (CSS Syntax, section 5).
pub(crate) fn split_declarations(style: &str) -> Vec<&str> {
    let mut parts = Vec::new();
    let mut start = 0;
    let mut quote = None;
    let mut depth = 0_usize;
    let mut characters = style.char_indices().peekable();
    while let Some((at, character)) = characters.next() {
        match (quote, character) {
            (_, '\\') => {
                characters.next();
            }
            (Some(open), _) => {
                // A line break ends a broken string.
                if character == open || character == '\n' {
                    quote = None;
                }
            }
            (None, '"' | '\'') => quote = Some(character),
            (None, '/') if characters.peek().is_some_and(|(_, next)| *next == '*') => {
                characters.next();
                let mut last = ' ';
                for (_, next) in characters.by_ref() {
                    if last == '*' && next == '/' {
                        break;
                    }
                    last = next;
                }
            }
            (None, '(' | '[' | '{') => depth += 1,
            (None, ')' | ']' | '}') => depth = depth.saturating_sub(1),
            (None, ';') if depth == 0 => {
                parts.push(&style[start..at]);
                start = at + 1;
            }
            _ => {}
        }
    }
    parts.push(&style[start..]);
    parts
}

/// Whether a declaration can load something or run a script. It reads the
/// text with its escapes replaced, so that another way to write a function's
/// name doesn't get past it, and both with and without comments: the start of
/// one in a string would hide what comes after the string.
fn loads(declaration: &str) -> bool {
    let with_comments = plain_css(declaration, true);
    let text = plain_css(declaration, false);
    let functions = [
        "url(",
        "src(",
        "image(",
        "image-set(",
        "cross-fade(",
        "element(",
        "paint(",
        "expression(",
    ];
    functions
        .iter()
        .any(|function| text.contains(function) || with_comments.contains(function))
        || ["behavior", "-moz-binding", "@import"]
            .iter()
            .any(|name| text.trim_start().starts_with(name))
}

/// CSS in ASCII-lowercase with escapes replaced, and comments removed unless
/// they are to stay.
fn plain_css(text: &str, comments: bool) -> String {
    let mut plain = String::with_capacity(text.len());
    let mut characters = text.chars().peekable();
    while let Some(character) = characters.next() {
        if character == '/' && !comments && characters.peek() == Some(&'*') {
            characters.next();
            let mut last = ' ';
            for next in characters.by_ref() {
                if last == '*' && next == '/' {
                    break;
                }
                last = next;
            }
        } else if character == '\\' {
            let mut code = 0;
            let mut digits = 0;
            while let Some(digit) = characters
                .peek()
                .and_then(|next| next.to_digit(16))
                .filter(|_| digits < 6)
            {
                code = code * 16 + digit;
                digits += 1;
                characters.next();
            }
            if digits == 0 {
                // An escaped line break in a string is nothing.
                plain.extend(characters.next().filter(|next| *next != '\n'));
            } else {
                // One white space ends the escape, and CR LF is one.
                if characters.next_if(|next| is_space(*next)) == Some('\r') {
                    characters.next_if_eq(&'\n');
                }
                plain.push(char::from_u32(code).unwrap_or('\u{fffd}'));
            }
        } else {
            plain.push(character);
        }
    }
    plain.make_ascii_lowercase();
    plain
}

#[cfg(test)]
#[path = "html_clean_tests.rs"]
mod tests;
