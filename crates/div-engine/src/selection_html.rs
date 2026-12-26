//! The selection as HTML: what a copy and a drag give as `text/html`.
//!
//! The markup holds the selected part of the tree with its attributes, the
//! formatting the selection starts inside, and the list or table its items
//! are in. The outermost nodes also carry the inherited style they had in
//! the page, so that they look the same elsewhere.

use crate::html_serialize::VOID;
use crate::page_text::{authored_children, PageText};
use crate::{escape_html, Engine, EngineError};
use div_dom::{ElementTag, NodeId};
use div_geometry::LengthType;
use div_style::{
    Color, ComputedStyle, Display, FontFamily, FontStyleEnum, FontVariantCaps,
    FontVariantLigatures, GenericFontFamily, TextAlign, TextTransform, UserSelect, WhiteSpace,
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
            if is_kept_around(name) {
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
        Ok(Some(writer.html).filter(|html| !html.is_empty()))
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

fn is_kept_around(name: &str) -> bool {
    matches!(
        name,
        "a" | "abbr"
            | "b"
            | "big"
            | "cite"
            | "code"
            | "del"
            | "dfn"
            | "dl"
            | "em"
            | "font"
            | "h1"
            | "h2"
            | "h3"
            | "h4"
            | "h5"
            | "h6"
            | "i"
            | "ins"
            | "kbd"
            | "mark"
            | "ol"
            | "pre"
            | "q"
            | "s"
            | "samp"
            | "small"
            | "strike"
            | "strong"
            | "sub"
            | "sup"
            | "table"
            | "tbody"
            | "tfoot"
            | "thead"
            | "tr"
            | "tt"
            | "u"
            | "ul"
            | "var"
    )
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
            let selected = escape_html(selected, false);
            if outermost {
                let style = format!(
                    "{}display: inline !important; float: none;",
                    copied_style(&data.style)
                );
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
        self.html.push('<');
        self.html.push_str(&name);
        let own = engine
            .document
            .attribute(node, "style")
            .unwrap_or_default()
            .trim();
        let style = if outermost {
            let mut style = copied_style(&data.style);
            style.push_str(own);
            style
        } else {
            own.to_owned()
        };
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
        self.children(node, depth, false);
        self.html.push_str("</");
        self.html.push_str(&name);
        self.html.push('>');
    }
}

/// The inherited part of a style that a copy carries, in the order and
/// spelling pinned Chromium 147 writes it (`rich-clipboard-v1`).
fn copied_style(style: &ComputedStyle) -> String {
    let mut css = String::new();
    let mut set = |property: &str, value: &str| {
        css.push_str(property);
        css.push_str(": ");
        css.push_str(value);
        css.push_str("; ");
    };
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
    set("text-decoration-thickness", "initial");
    set("text-decoration-style", "initial");
    set("text-decoration-color", "initial");
    css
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
