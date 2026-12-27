//! The selection as HTML: what a copy and a drag give as `text/html`.
//!
//! The markup holds the selected part of the tree with its attributes, the
//! formatting the selection starts inside, and the list or table its items
//! are in. The outermost nodes also carry the inherited style they had in
//! the page, so that they look the same elsewhere.

use crate::html_clean::split_declarations;
use crate::html_serialize::VOID;
use crate::html_tokens::is_space;
use crate::page_text::{authored_children, PageText};
use crate::{escape_html, Engine, EngineError, NodeHandle};
use div_dom::{ElementTag, NodeId};
use div_geometry::LengthType;
use div_style::{
    Color, ComputedStyle, Display, FontFamily, FontStyleEnum, FontVariantCaps,
    FontVariantLigatures, GenericFontFamily, TextAlign, TextTransform, UserSelect, WhiteSpace,
    WhiteSpaceCollapse,
};

type Place = (NodeId, usize);

impl Engine {
    /// The selection as HTML, or `None` when nothing is selected.
    pub fn page_selection_html(&mut self) -> Result<Option<String>, EngineError> {
        self.update()?;
        let Some(page) = PageText::build(self) else {
            return Ok(None);
        };
        let ends = self
            .selected_gaps(&page)
            .and_then(|(from, to)| Some((page.start_place(from)?, page.end_place(to)?)));
        let Some((start, end)) = ends else {
            return Ok(None);
        };
        let mut writer = Writer {
            engine: self,
            start: self.path(start.0),
            end: self.path(end.0),
            from: start.1,
            to: end.1,
            html: String::new(),
        };
        let ancestor = writer
            .start
            .iter()
            .zip(&writer.end)
            .take_while(|(a, b)| a == b)
            .count();
        // The deepest element around both ends.
        let mut depth = ancestor.max(1) - 1;
        if self.document.node(writer.start[depth]).tag == ElementTag::Text {
            depth -= 1;
        }
        // Formatting around the whole selection, a link or a list are part
        // of what was copied; a paragraph or a page's layout is not.
        let mut top = depth;
        for at in (1..=depth).rev() {
            let name = self.name(writer.start[at]);
            // An item goes with its list only as a whole.
            if is_kept_around(name) || name == "li" && writer.holds_whole(at) {
                top = at;
                continue;
            }
            let block = self
                .document
                .node(writer.start[at])
                .style
                .display
                .is_block_level();
            if matches!(name, "td" | "th" | "caption" | "li") || at != depth && block {
                break;
            }
        }
        let around = is_kept_around(self.name(writer.start[top]));
        if around {
            writer.node(writer.start[top], top, true);
        } else {
            writer.children(writer.start[depth], depth, true);
        }
        let mut html = writer.html;
        if !html.is_empty() && self.page_selection_text(true)?.ends_with('\n') {
            // The selection ends in front of the next line: a paste starts it.
            html.push_str("<br class=\"Apple-interchange-newline\">");
        }
        Ok(Some(html).filter(|html| !html.is_empty()))
    }

    /// The element that a clipboard event about the page's selection goes to:
    /// the one its start is in. `None` without a selection.
    pub fn selection_event_target(&self) -> Option<NodeHandle> {
        let selection = self.page_selection()?;
        let start = PageText::build(self).and_then(|page| {
            let (from, _) = self.selected_gaps(&page)?;
            let (node, offset) = page.start_place(from)?;
            Some(self.page_point((node, offset))?.node)
        });
        let node = start.unwrap_or(selection.anchor.node);
        match self.is_authored_element(node) {
            Ok(true) => Some(node),
            _ => self.parent(node).ok().flatten(),
        }
    }

    /// The nodes from the root to `node`.
    fn path(&self, node: NodeId) -> Vec<NodeId> {
        let mut path = Vec::new();
        let mut current = node;
        while !current.is_none() {
            path.push(current);
            current = self.document.node(current).parent;
        }
        path.reverse();
        path
    }

    fn name(&self, node: NodeId) -> &str {
        self.document.node(node).local_name().unwrap_or_default()
    }
}

/// What a selection inside it keeps around itself; other elements only leave
/// their style (`rich-clipboard-v1`, `in-*`).
fn is_kept_around(name: &str) -> bool {
    matches!(
        name,
        "a" | "b"
            | "dl"
            | "em"
            | "h1"
            | "h2"
            | "h3"
            | "h4"
            | "h5"
            | "h6"
            | "i"
            | "menu"
            | "ol"
            | "pre"
            | "s"
            | "strike"
            | "strong"
            | "table"
            | "tbody"
            | "tfoot"
            | "thead"
            | "tr"
            | "u"
            | "ul"
    )
}

/// The properties that HTML's own style sheet sets on an element. A copy
/// leaves them out: the element gives them again.
fn set_by_element(name: &str, is_link: bool) -> &'static [&'static str] {
    match name {
        "a" if is_link => &["color", "text-decoration"],
        "abbr" | "del" | "ins" | "s" | "strike" | "u" => &["text-decoration"],
        "address" | "cite" | "dfn" | "em" | "i" | "var" => &["font-style"],
        "b" | "strong" => &["font-weight"],
        "big" | "small" | "sub" | "sup" => &["font-size"],
        "caption" | "center" => &["text-align"],
        "code" | "kbd" | "samp" | "tt" => &["font-family", "font-size"],
        "font" => &["color", "font-family", "font-size"],
        "h1" | "h2" | "h3" | "h4" | "h5" | "h6" => &["font-size", "font-weight"],
        "mark" => &["background-color", "color"],
        "listing" | "plaintext" | "pre" | "xmp" => &["font-family", "white-space"],
        "table" => &["text-indent"],
        "th" => &["font-weight", "text-align"],
        _ => &[],
    }
}

/// Whether a declaration of `declared` also sets `property`.
fn declares(declared: &str, property: &str) -> bool {
    property
        .strip_prefix(declared)
        .is_some_and(|rest| rest.is_empty() || rest.starts_with('-'))
}

struct Writer<'a> {
    engine: &'a Engine,
    /// The nodes from the root to each end, and the ends' offsets.
    start: Vec<NodeId>,
    end: Vec<NodeId>,
    from: usize,
    to: usize,
    html: String,
}

impl Writer<'_> {
    /// Whether the selection holds all of the node at `depth` in both paths.
    fn holds_whole(&self, depth: usize) -> bool {
        let document = &self.engine.document;
        let shown = |node: &NodeId| {
            let data = document.node(*node);
            data.tag != ElementTag::Text
                || !data
                    .text
                    .as_deref()
                    .unwrap_or_default()
                    .chars()
                    .all(is_space)
        };
        let at_edge = |path: &[NodeId], first: bool| {
            path[depth..].windows(2).all(|pair| {
                let mut children = authored_children(document, pair[0]).filter(shown);
                let edge = if first {
                    children.next()
                } else {
                    children.last()
                };
                edge == Some(pair[1])
            })
        };
        let length = |path: &[NodeId]| {
            let text = path
                .last()
                .and_then(|node| document.node(*node).text.as_deref());
            text.map_or(0, |text| text.trim_end_matches(is_space).len())
        };
        at_edge(&self.start, true)
            && at_edge(&self.end, false)
            && self.from == 0
            && self.to >= length(&self.end)
    }

    /// Whether white space only lays out the source: a block is beside it, or
    /// nothing is.
    fn is_between_blocks(&self, node: NodeId) -> bool {
        let document = &self.engine.document;
        let parent = document.node(node).parent;
        let siblings: Vec<NodeId> = authored_children(document, parent).collect();
        let at = siblings.iter().position(|sibling| *sibling == node);
        let is_block = |at: Option<usize>| {
            let sibling = at.and_then(|at| siblings.get(at));
            let edge = document.node(parent).style.display.is_block_level();
            sibling.map_or(edge, |node| {
                document.node(*node).style.display.is_block_level()
            })
        };
        at.is_some_and(|at| is_block(at.checked_sub(1)) || is_block(Some(at + 1)))
    }

    /// The `style` attribute of a copied element: what the app's style sheets
    /// set, then for an outermost element the rest of what it inherits, then
    /// its own declarations.
    fn element_style(&self, node: NodeId, name: &str, outermost: bool) -> String {
        let engine = self.engine;
        let document = &engine.document;
        let data = document.node(node);
        let own = document.attribute(node, "style").unwrap_or_default();
        let own: Vec<(String, &str)> = split_declarations(own)
            .into_iter()
            .filter_map(|declaration| declaration.split_once(':'))
            .map(|(name, value)| (name.trim().to_ascii_lowercase(), value.trim()))
            .collect();
        let is_link = document.attribute(node, "href").is_some();
        let by_element = set_by_element(name, is_link);
        let is_set = |property: &str| {
            by_element.iter().any(|known| declares(known, property))
                || own.iter().any(|(known, _)| declares(known, property))
        };
        let around = inherited_values(&document.node(data.parent).style);
        let mut by_sheet = Vec::new();
        let mut inherited = Vec::new();
        for (index, (property, value)) in inherited_values(&data.style).into_iter().enumerate() {
            if is_set(property) {
                continue;
            }
            let same = around
                .get(index)
                .is_some_and(|(_, inherited)| *inherited == value);
            if same {
                inherited.push((property, value));
            } else {
                by_sheet.push((property, value));
            }
        }
        if !is_set("background-color") {
            by_sheet.extend(background(&data.style).map(|value| ("background-color", value)));
        }
        let mut decoration = Vec::new();
        if !is_set("text-decoration") && !is_set("text-decoration-line") {
            if let Some(line) = decoration_line(&data.style) {
                by_sheet.push(("text-decoration", line));
            } else {
                for property in [
                    "text-decoration-thickness",
                    "text-decoration-style",
                    "text-decoration-color",
                ] {
                    decoration.push((property, "initial".to_owned()));
                }
            }
        }
        let mut style = write_style(by_sheet);
        if outermost {
            style.push_str(&write_style(inherited));
            style.push_str(&write_style(decoration));
        }
        for (property, value) in own {
            style.push_str(&format!("{property}: {value}; "));
        }
        style
    }

    /// Write the selected children of an element at `depth` in the paths.
    fn children(&mut self, node: NodeId, depth: usize, outermost: bool) {
        let children: Vec<NodeId> = authored_children(&self.engine.document, node).collect();
        let on = |path: &[NodeId]| {
            (path.get(depth) == Some(&node))
                .then(|| path.get(depth + 1))
                .flatten()
                .and_then(|next| children.iter().position(|child| child == next))
        };
        let edge = |path: &[NodeId], offset: usize| {
            // An end in the element itself is between two children.
            (path.len() == depth + 1 && path.get(depth) == Some(&node)).then_some(offset)
        };
        let first = on(&self.start)
            .or(edge(&self.start, self.from))
            .unwrap_or(0);
        let last = on(&self.end)
            .map(|at| at + 1)
            .or(edge(&self.end, self.to))
            .unwrap_or(children.len());
        for child in children.into_iter().take(last).skip(first) {
            self.node(child, depth + 1, outermost);
        }
    }

    fn node(&mut self, node: NodeId, depth: usize, outermost: bool) {
        let engine = self.engine;
        let data = engine.document.node(node);
        if data.tag == ElementTag::Text {
            let text = data.text.as_deref().unwrap_or_default();
            let from = if self.start.last() == Some(&node) {
                self.from
            } else {
                0
            };
            let to = if self.end.last() == Some(&node) {
                self.to
            } else {
                text.len()
            };
            let selected = text.get(from..to).unwrap_or_default();
            if selected.is_empty() || engine.effective_user_select(node).0 == UserSelect::None {
                return;
            }
            let collapses = data.style.white_space_collapse == WhiteSpaceCollapse::Collapse;
            let selected = if collapses {
                if selected.chars().all(is_space) && self.is_between_blocks(node) {
                    return;
                }
                collapse(selected)
            } else {
                selected.to_owned()
            };
            let selected = escape_html(&selected, false);
            if outermost {
                let mut style = write_style(inherited_values(&data.style));
                let decoration = "text-decoration-thickness: initial; \
                                  text-decoration-style: initial; \
                                  text-decoration-color: initial; ";
                let around = &engine.document.node(data.parent).style;
                if let Some(background) = background(around) {
                    style.push_str(&format!("background-color: {background}; "));
                }
                match decoration_line(around) {
                    Some(line) => style.push_str(&format!("text-decoration: {line}; ")),
                    None => style.push_str(decoration),
                }
                style.push_str("display: inline !important; float: none;");
                self.html.push_str("<span style=\"");
                self.html.push_str(&escape_html(&style, true));
                self.html.push_str("\">");
                self.html.push_str(&selected);
                self.html.push_str("</span>");
            } else {
                self.html.push_str(&selected);
            }
            return;
        }
        if data.style.display == Display::None {
            return;
        }
        let name = engine.name(node).to_owned();
        if name.is_empty() {
            return self.children(node, depth, outermost);
        }
        let before = self.html.len();
        self.html.push('<');
        self.html.push_str(&name);
        let style = self.element_style(node, &name, outermost);
        let attributes = data
            .attributes
            .iter()
            .filter(|(name, _)| {
                *name != "style" && !Engine::ENGINE_MARKER_ATTRIBUTES.contains(name)
            })
            .map(|(name, value)| (name.to_owned(), value.to_owned()));
        let style = (!style.is_empty()).then(|| ("style".to_owned(), style.trim_end().to_owned()));
        for (attribute, value) in attributes.chain(style) {
            self.html.push(' ');
            self.html.push_str(&attribute);
            self.html.push_str("=\"");
            self.html.push_str(&escape_html(&value, true));
            self.html.push('"');
        }
        self.html.push('>');
        if VOID.contains(&name.as_str()) {
            return;
        }
        let inside = self.html.len();
        self.children(node, depth, false);
        // Nothing of an element is selected when an end of the selection is
        // at its edge, or when it can't be selected.
        let at_end = [&self.start, &self.end]
            .iter()
            .any(|path| path.get(depth) == Some(&node));
        let unselectable = engine.effective_user_select(node).0 == UserSelect::None;
        let is_cell = matches!(name.as_str(), "td" | "th");
        if self.html.len() == inside && (at_end && !is_cell || unselectable) {
            self.html.truncate(before);
            return;
        }
        self.html.push_str("</");
        self.html.push_str(&name);
        self.html.push('>');
    }
}

/// The inherited part of a style that a copy carries, in the order and
/// spelling pinned Chromium 147 writes it (`rich-clipboard-v1`).
fn inherited_values(style: &ComputedStyle) -> Vec<(&'static str, String)> {
    let mut values = Vec::new();
    let mut set = |property, value: &str| values.push((property, value.to_owned()));
    let spacing = |value: f32| {
        if value == 0.0 {
            "normal".to_owned()
        } else {
            pixels(value)
        }
    };
    set("color", &color(style.color));
    set("font-family", &families(&style.font_family.families));
    set("font-size", &pixels(style.font_size));
    set(
        "font-style",
        &match style.font_style {
            FontStyleEnum::Normal => "normal".to_owned(),
            FontStyleEnum::Italic => "italic".to_owned(),
            FontStyleEnum::Oblique(angle) => format!("oblique {}deg", number(angle)),
        },
    );
    if style.font_variant_ligatures == FontVariantLigatures::NORMAL {
        set("font-variant-ligatures", "normal");
    }
    set(
        "font-variant-caps",
        match style.font_variant_caps {
            FontVariantCaps::Normal => "normal",
            FontVariantCaps::SmallCaps => "small-caps",
            FontVariantCaps::AllSmallCaps => "all-small-caps",
            FontVariantCaps::PetiteCaps => "petite-caps",
            FontVariantCaps::AllPetiteCaps => "all-petite-caps",
            FontVariantCaps::Unicase => "unicase",
            FontVariantCaps::TitlingCaps => "titling-caps",
        },
    );
    set("font-weight", &number(style.font_weight.0));
    set("letter-spacing", &spacing(style.letter_spacing));
    set("orphans", &style.orphans.to_string());
    set(
        "text-align",
        match style.text_align {
            TextAlign::Left => "left",
            TextAlign::Right => "right",
            TextAlign::Center => "center",
            TextAlign::Justify => "justify",
            TextAlign::Start => "start",
            TextAlign::End => "end",
        },
    );
    if style.text_indent.length_type() == LengthType::Fixed {
        set("text-indent", &pixels(style.text_indent.value()));
    }
    set(
        "text-transform",
        match style.text_transform {
            TextTransform::None => "none",
            TextTransform::Capitalize => "capitalize",
            TextTransform::Uppercase => "uppercase",
            TextTransform::Lowercase => "lowercase",
            TextTransform::FullWidth => "full-width",
            TextTransform::FullSizeKana => "full-size-kana",
            TextTransform::MathAuto => "math-auto",
        },
    );
    set("widows", &style.widows.to_string());
    set("word-spacing", &pixels(style.word_spacing));
    if style.text_stroke_width.length_type() == LengthType::Fixed {
        set(
            "-webkit-text-stroke-width",
            &pixels(style.text_stroke_width.value()),
        );
    }
    set(
        "white-space",
        match style.white_space {
            WhiteSpace::Normal => "normal",
            WhiteSpace::Nowrap => "nowrap",
            WhiteSpace::Pre => "pre",
            WhiteSpace::PreWrap => "pre-wrap",
            WhiteSpace::PreLine => "pre-line",
            WhiteSpace::BreakSpaces => "break-spaces",
        },
    );
    values
}

fn write_style(values: impl IntoIterator<Item = (&'static str, String)>) -> String {
    values
        .into_iter()
        .map(|(property, value)| format!("{property}: {value}; "))
        .collect()
}

/// The element's own background, unless it is transparent.
fn background(style: &ComputedStyle) -> Option<String> {
    let background = style.background_color;
    (background.a > 0.0).then(|| color(background))
}

/// The lines the element itself draws along its text.
fn decoration_line(style: &ComputedStyle) -> Option<String> {
    let line = style.text_decoration_line;
    let drawn: Vec<&str> = [
        (line.has_underline(), "underline"),
        (line.has_overline(), "overline"),
        (line.has_line_through(), "line-through"),
    ]
    .into_iter()
    .filter_map(|(drawn, name)| drawn.then_some(name))
    .collect();
    (!drawn.is_empty()).then(|| drawn.join(" "))
}

/// Runs of white space as the one space they show as.
fn collapse(text: &str) -> String {
    let mut collapsed = String::with_capacity(text.len());
    for character in text.chars() {
        if !is_space(character) {
            collapsed.push(character);
        } else if !collapsed.ends_with(' ') {
            collapsed.push(' ');
        }
    }
    collapsed
}

/// A number as CSS writes it: at most six digits, no trailing zeros.
fn number(value: f32) -> String {
    let digits = (value.abs().max(1.0).log10().floor() as usize) + 1;
    let text = format!("{value:.*}", 6_usize.saturating_sub(digits));
    if text.contains('.') {
        text.trim_end_matches('0').trim_end_matches('.').to_owned()
    } else {
        text
    }
}

fn pixels(value: f32) -> String {
    format!("{}px", number(value))
}

/// A computed colour (CSS Color 4, "Serializing sRGB values").
fn color(color: Color) -> String {
    let byte = |value: f32| (value * 255.0).round().clamp(0.0, 255.0) as u8;
    let (r, g, b) = (byte(color.r), byte(color.g), byte(color.b));
    let alpha = f32::from(byte(color.a));
    if alpha >= 255.0 {
        return format!("rgb({r}, {g}, {b})");
    }
    let hundredths = (alpha / 255.0 * 100.0).round() / 100.0;
    let alpha = if (hundredths * 255.0).round() == alpha {
        hundredths
    } else {
        (alpha / 255.0 * 1000.0).round() / 1000.0
    };
    format!("rgba({r}, {g}, {b}, {})", number(alpha))
}

fn families(families: &[FontFamily]) -> String {
    let names: Vec<String> = families
        .iter()
        .map(|family| match family {
            FontFamily::Named(name) => {
                let plain = name
                    .chars()
                    .all(|next| next.is_alphanumeric() || matches!(next, '-' | '_'))
                    && !name.starts_with(|first: char| first.is_ascii_digit());
                if plain {
                    name.clone()
                } else {
                    format!("\"{}\"", name.replace('\\', "\\\\").replace('"', "\\\""))
                }
            }
            FontFamily::Generic(family) => match family {
                GenericFontFamily::None | GenericFontFamily::Serif => "serif",
                GenericFontFamily::SansSerif => "sans-serif",
                GenericFontFamily::Monospace => "monospace",
                GenericFontFamily::Cursive => "cursive",
                GenericFontFamily::Fantasy => "fantasy",
                GenericFontFamily::SystemUi => "system-ui",
                GenericFontFamily::Math => "math",
                GenericFontFamily::Emoji => "emoji",
                GenericFontFamily::FangSong => "fangsong",
                GenericFontFamily::UiSerif => "ui-serif",
                GenericFontFamily::UiSansSerif => "ui-sans-serif",
                GenericFontFamily::UiMonospace => "ui-monospace",
                GenericFontFamily::UiRounded => "ui-rounded",
            }
            .to_owned(),
        })
        .collect();
    names.join(", ")
}
