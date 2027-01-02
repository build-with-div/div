//! Pages for comparisons with recordings: small markup, the bundled fonts, and
//! the bounds of what is red.

use div::prelude::*;
use div::typed_style::stylesheet::StyleSheet;
use div::{Document, Element};

const AHEM: &[u8] = include_bytes!("../../../div-text/fonts/Ahem.ttf");
const DEJAVU: &[u8] = include_bytes!("../../../div-text/fonts/DejaVuSans.ttf");
const RED: [u8; 3] = [255, 0, 0];

/// The page on a display with `scale` device pixels to a CSS pixel,
/// and what of `css` Div does not know.
pub fn page_and_report(css: &str, scale: f64) -> (Document, String) {
    // On a Mac the recordings have the text of the system, whose smoothing
    // makes a glyph up to a pixel wider on each side.
    let options = if cfg!(target_os = "macos") {
        EngineOptions {
            raster_configuration: RasterConfiguration::chromium(),
        }
    } else {
        EngineOptions::default()
    };
    let document = Document::with_options(
        ViewportMetrics::from_logical_size(800.0, 600.0, scale).unwrap(),
        options,
    )
    .unwrap();
    for (name, bytes) in [("Ahem", AHEM), ("DejaVu", DEJAVU)] {
        document
            .register_font_face(
                std::sync::Arc::<[u8]>::from(bytes),
                FontFaceDescriptor::new(name),
            )
            .unwrap();
    }
    let (sheet, report) = StyleSheet::from_css(css);
    document.adopt_stylesheet(&sheet).unwrap();
    let problems = report.is_empty().then(String::new);
    (document, problems.unwrap_or_else(|| format!("{report:?}")))
}

/// Whether `css` has a picture in a marker or in `content`. Div has none of
/// these, and says so for the declaration (`report` of [`page_and_report`]).
pub fn is_unread_picture(css: &str, report: &str) -> bool {
    let has_picture = css.contains("url(") || css.contains("gradient(");
    assert_eq!(has_picture, !report.is_empty(), "{css}: {report}");
    has_picture
}

/// An element of a page, and the index of its parent among them.
pub struct Node {
    pub tag: String,
    pub class: String,
    pub element: Element,
    pub parent: Option<usize>,
}

/// Append the elements of `markup`, in which `li` ends where the next one or
/// the list does. Text goes into a `span`, whose box is the text's.
pub fn fill(document: &Document, markup: &str) -> Vec<Node> {
    let mut nodes: Vec<Node> = Vec::new();
    let mut open: Vec<usize> = Vec::new();
    let append = |nodes: &mut Vec<Node>, open: &[usize], tag: &str| {
        let element = Element::create(document, tag).unwrap();
        let parent = open.last().copied();
        match parent {
            Some(parent) => nodes[parent].element.append_child(&element).unwrap(),
            None => document.body().append_child(&element).unwrap(),
        };
        nodes.push(Node {
            tag: tag.to_owned(),
            class: String::new(),
            element: element.clone(),
            parent,
        });
        element
    };
    let mut rest = markup;
    while !rest.is_empty() {
        let Some(tag) = rest.strip_prefix('<') else {
            let end = rest.find('<').unwrap_or(rest.len());
            let span = append(&mut nodes, &open, "span");
            span.set_text(&rest[..end]).unwrap();
            rest = &rest[end..];
            continue;
        };
        let end = tag.find('>').unwrap();
        let (tag, after) = (&tag[..end], &tag[end + 1..]);
        rest = after;
        let name = tag.split(' ').next().unwrap();
        if let Some(name) = name.strip_prefix('/') {
            while nodes[open.pop().unwrap()].tag != name {}
            continue;
        }
        if name == "li" && open.last().is_some_and(|last| nodes[*last].tag == "li") {
            open.pop();
        }
        let element = append(&mut nodes, &open, name);
        for attribute in tag[name.len()..].split_terminator(' ').skip(1) {
            let (name, value) = attribute.split_once('=').unwrap_or((attribute, ""));
            let value = value.trim_matches('\'');
            element.set_attribute(name, value).unwrap();
            if name == "class" {
                nodes.last_mut().unwrap().class = value.to_owned();
            }
        }
        // These have no end tag.
        if !["br", "img"].contains(&name) {
            open.push(nodes.len() - 1);
        }
    }
    nodes
}

/// The places of the elements that are `li`, by tag or by class.
pub fn items(nodes: &[Node]) -> Vec<usize> {
    let is_item = |node: &Node| node.tag == "li" || node.class == "li";
    (0..nodes.len()).filter(|at| is_item(&nodes[*at])).collect()
}

pub fn first_child(nodes: &[Node], parent: usize) -> Option<&Node> {
    nodes.iter().find(|node| node.parent == Some(parent))
}

/// Compare with `gaps`, which names the cases that differ and why.
pub fn finish(wrong: Vec<(String, String)>, gaps: &[(&str, &str)]) {
    let gap = |name: &str| gaps.iter().position(|(gap, _)| name.starts_with(gap));
    let found: Vec<String> = wrong
        .iter()
        .filter(|(name, _)| gap(name).is_none())
        .map(|(name, text)| format!("{name}: {text}"))
        .collect();
    let gone: Vec<&str> = (gaps.iter().enumerate())
        .filter(|(index, _)| !wrong.iter().any(|(name, _)| gap(name) == Some(*index)))
        .map(|(_, (gap, _))| *gap)
        .collect();
    assert!(
        found.is_empty() && gone.is_empty(),
        "{} differ: {found:#?}\nno longer different: {gone:?}",
        found.len()
    );
}

/// The bounds of what is red in the page's top left corner.
pub fn red_bounds(document: &Document, scale: usize) -> Option<[usize; 4]> {
    let bitmap = document.render_to_bitmap().unwrap();
    let mut bounds: Option<[usize; 4]> = None;
    for y in 0..160 * scale {
        for x in 0..300 * scale {
            let at = y * bitmap.stride() + x * 4;
            if bitmap.pixels()[at..at + 3] == RED {
                let [left, top, right, bottom] = bounds.unwrap_or([x, y, x + 1, y + 1]);
                bounds = Some([left.min(x), top.min(y), right.max(x + 1), bottom.max(y + 1)]);
            }
        }
    }
    bounds
}
