//! The links of a printed document: where they are on each page, and the
//! address or the page they go to.
//!
//! What counts and how large a link is follows the PDF files of Chrome 147
//! (the `link-` cases of `tests/fidelity/fixtures/print-v1`): a link in a line
//! has one area for each of its lines, and one for each box in it that is not
//! inline; a link that is a box has one area, with what sticks out of it.

use std::collections::{HashMap, HashSet};

use div_compositor::SceneRect;
use div_dom::{Document, ElementTag, NodeId};
use div_layout::{Fragment, FragmentKind};
use div_style::{Display, Visibility};

use crate::hit_geometry::WorldTransform;
use crate::Engine;

/// A link on a printed page.
#[derive(Debug, Clone, PartialEq)]
pub struct PrintedLink {
    /// A part of the page that the link covers, in CSS pixels. A link that
    /// goes over two lines is in the list twice.
    pub rect: SceneRect,
    pub target: LinkTarget,
}

/// What a link of a printed page goes to.
#[derive(Debug, Clone, PartialEq)]
pub enum LinkTarget {
    /// An address with its scheme, such as `https://example.com/` or
    /// `mailto:a@example.com`.
    Address(String),
    /// A place in the document, for a link such as `#terms`.
    Page {
        /// The page, counted from 1.
        number: usize,
        /// How far down on it, in CSS pixels. As in Chrome 147, this is the
        /// place's distance from the start of the page area, so the place
        /// comes into view a margin below the top.
        top: f64,
    },
}

/// What a link in the document goes to.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum LinkGoal {
    Address(String),
    Top,
    Element(NodeId),
}

/// The document's links, by their elements, and the elements they go to.
#[derive(Default)]
pub(crate) struct DocumentLinks {
    goals: HashMap<NodeId, LinkGoal>,
    targets: HashSet<NodeId>,
}

impl DocumentLinks {
    pub(crate) fn goal(&self, link: NodeId) -> Option<&LinkGoal> {
        self.goals.get(&link)
    }
}

/// The links and the places of links on one page, in device pixels from the
/// start of the page area.
#[derive(Default)]
pub(crate) struct PageLinks {
    /// The areas of links: left, top, right, bottom.
    pub(crate) areas: Vec<(NodeId, [f64; 4])>,
    /// How far down the elements are that a link goes to.
    pub(crate) places: Vec<(NodeId, f64)>,
}

impl Engine {
    /// The links in the document that go somewhere. An address without a
    /// scheme does not: a Div document has no address that completes it.
    pub(crate) fn document_links(&self) -> DocumentLinks {
        let mut links = DocumentLinks::default();
        let mut hrefs = Vec::new();
        let mut names = HashMap::new();
        let mut stack = vec![self.document.root()];
        while let Some(node) = stack.pop() {
            let data = self.document.node(node);
            if let Some(id) = data.plain_attribute("id") {
                names.entry((true, id)).or_insert(node);
            }
            let slot = self.node_slots.get(&node);
            let handle = slot.map(|index| self.handle_for_slot(*index));
            if handle.is_some_and(|handle| self.is_anchor(handle)) {
                if let Some(name) = data.plain_attribute("name") {
                    names.entry((false, name)).or_insert(node);
                }
                if let Some(href) = data.plain_attribute("href") {
                    hrefs.push((
                        node,
                        href.trim_matches(|one: char| one.is_ascii_whitespace()),
                    ));
                }
            }
            let children: Vec<_> = self.document.children(node).collect();
            stack.extend(children.into_iter().rev());
        }
        for (link, href) in hrefs {
            let goal = match href.strip_prefix('#') {
                Some(place) => place_goal(place, &names),
                None => has_scheme(href).then(|| LinkGoal::Address(in_ascii(href))),
            };
            if let Some(goal) = goal {
                if let LinkGoal::Element(target) = goal {
                    links.targets.insert(target);
                }
                links.goals.insert(link, goal);
            }
        }
        links
    }
}

/// HTML, "select the indicated part": the place as it is written, then
/// without its percent-encoding, and then `top`.
fn place_goal(place: &str, names: &HashMap<(bool, &str), NodeId>) -> Option<LinkGoal> {
    if place.is_empty() {
        return Some(LinkGoal::Top);
    }
    let decoded = div_paint::data_url::percent_decode(place);
    let decoded = String::from_utf8_lossy(&decoded);
    let named = [place, &*decoded].into_iter().find_map(|name| {
        names
            .get(&(true, name))
            .or_else(|| names.get(&(false, name)))
    });
    match named {
        Some(element) => Some(LinkGoal::Element(*element)),
        None => decoded.eq_ignore_ascii_case("top").then_some(LinkGoal::Top),
    }
}

/// Whether the text starts with a scheme and its colon (URL Standard).
fn has_scheme(address: &str) -> bool {
    address.split_once(':').is_some_and(|(scheme, _)| {
        scheme.starts_with(|one: char| one.is_ascii_alphabetic())
            && scheme
                .chars()
                .all(|one| one.is_ascii_alphanumeric() || matches!(one, '+' | '-' | '.'))
    })
}

/// The address in printable ASCII, which is what a PDF file takes.
fn in_ascii(address: &str) -> String {
    let mut text = String::with_capacity(address.len());
    for byte in address.bytes() {
        if byte.is_ascii_graphic() {
            text.push(byte as char);
        } else {
            text.push_str(&format!("%{byte:02X}"));
        }
    }
    text
}

/// The links on a page, whose content is `tree` and `width` and `height`
/// large.
pub(crate) fn page_links(
    document: &Document,
    links: &DocumentLinks,
    tree: &Fragment,
    (width, height): (f64, f64),
) -> PageLinks {
    let mut walk = Walk {
        document,
        links,
        height,
        boxes: HashMap::new(),
        found: PageLinks::default(),
    };
    if !links.goals.is_empty() {
        let page = [0.0, 0.0, width, height];
        walk.fragment(tree, WorldTransform::IDENTITY, page);
    }
    walk.found
}

struct Walk<'a> {
    document: &'a Document,
    links: &'a DocumentLinks,
    height: f64,
    /// The boxes in links, by their place among the areas.
    boxes: HashMap<NodeId, usize>,
    found: PageLinks,
}

impl Walk<'_> {
    fn fragment(&mut self, fragment: &Fragment, parent: WorldTransform, clip: [f64; 4]) {
        let offset = (fragment.offset.left.to_f64(), fragment.offset.top.to_f64());
        let mut world = parent.then(WorldTransform::translate(offset.0, offset.1));
        let mut inner_clip = clip;
        if !fragment.node_id.is_none() {
            let data = self.document.node(fragment.node_id);
            let is_text = data.tag == ElementTag::Text;
            let owns_box = fragment.owns_authored_projection_box() && !is_text;
            let border_box = fragment.border_box_rect();
            if owns_box {
                if data.style.opacity <= 0.0 {
                    return;
                }
                if data.style.has_transform() {
                    let resolved = fragment.resolved_transform.unwrap_or_else(|| {
                        div_layout::resolved_fragment_transform(fragment, &data.style)
                    });
                    world = world.then(WorldTransform(resolved.local_applied));
                }
            }
            let part = |left: f64, top: f64, width: f64, height: f64| {
                let place = world.then(WorldTransform::translate(left, top));
                let rect = place.map_rect(width as f32, height as f32);
                let [left, top] = [rect.x, rect.y].map(f64::from);
                [
                    left,
                    top,
                    left + f64::from(rect.width),
                    top + f64::from(rect.height),
                ]
            };
            let [left, top, width, height] = [
                border_box.offset.left,
                border_box.offset.top,
                border_box.size.width,
                border_box.size.height,
            ]
            .map(|side| side.to_f64());
            if owns_box || fragment.kind == FragmentKind::Text {
                let whole = part(left, top, width, height);
                if owns_box
                    && self.links.targets.contains(&fragment.node_id)
                    && (0.0..self.height).contains(&whole[1])
                {
                    self.found.places.push((fragment.node_id, whole[1]));
                }
                self.add(fragment.node_id, is_text, cut(whole, clip));
            }
            if owns_box && fragment.has_overflow_clip && fragment.kind != FragmentKind::Viewport {
                let edges = [
                    fragment.border.left,
                    fragment.border.top,
                    fragment.border.right,
                    fragment.border.bottom,
                ]
                .map(|side| side.to_f64());
                let padding_box = part(
                    left + edges[0],
                    top + edges[1],
                    (width - edges[0] - edges[2]).max(0.0),
                    (height - edges[1] - edges[3]).max(0.0),
                );
                inner_clip = cut(padding_box, clip);
            }
        }
        for child in &fragment.children {
            self.fragment(child, world, inner_clip);
        }
    }

    /// Add what a box or a text shows to the link it is in.
    fn add(&mut self, node: NodeId, is_text: bool, area: [f64; 4]) {
        if area[2] <= area[0] || area[3] <= area[1] {
            return;
        }
        let Some((link, holder)) = self.link_around(node) else {
            return;
        };
        let styled = if is_text {
            self.document.node(node).parent
        } else {
            node
        };
        if self.document.node(styled).style.visibility != Visibility::Visible {
            return;
        }
        let areas = &mut self.found.areas;
        match holder {
            // Its own part of a line covers what is inline in it.
            None if node == link => areas.push((link, area)),
            None => {}
            Some(holder) => match self.boxes.get(&holder) {
                Some(&index) => {
                    let [left, top, right, bottom] = areas[index].1;
                    areas[index].1 = [
                        left.min(area[0]),
                        top.min(area[1]),
                        right.max(area[2]),
                        bottom.max(area[3]),
                    ];
                }
                None => {
                    self.boxes.insert(holder, areas.len());
                    areas.push((link, area));
                }
            },
        }
    }

    /// The link around a node, and the outermost box in it that is not inline,
    /// which can be the link itself. A positioned box is not in the link.
    fn link_around(&self, node: NodeId) -> Option<(NodeId, Option<NodeId>)> {
        let mut holder = None;
        let mut one = node;
        while !one.is_none() {
            let data = self.document.node(one);
            let is_box = data.tag != ElementTag::Text
                && !matches!(data.style.display, Display::Inline | Display::Contents);
            if is_box {
                holder = Some(one);
            }
            if self.links.goals.contains_key(&one) {
                return Some((one, holder));
            }
            if data.tag != ElementTag::Text && data.style.position.is_absolutely_positioned() {
                return None;
            }
            one = data.parent;
        }
        None
    }
}

fn cut(one: [f64; 4], other: [f64; 4]) -> [f64; 4] {
    [
        one[0].max(other[0]),
        one[1].max(other[1]),
        one[2].min(other[2]),
        one[3].min(other[3]),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    /// URL Standard, section 4.1: a scheme is a letter, then letters, digits,
    /// `+`, `-` and `.`.
    #[test]
    fn an_address_has_a_scheme() {
        for address in ["https://example.com", "mailto:a@example.com", "x-y+1.2:z"] {
            assert!(has_scheme(address), "{address}");
        }
        for address in ["", "page.html", "/a:b", "1a:b", ":a", "a b:c", "?a=b:c"] {
            assert!(!has_scheme(address), "{address}");
        }
        assert_eq!(in_ascii("https://a/\u{e9} b"), "https://a/%C3%A9%20b");
    }
}
