//! The HTML in the `foreignObject` elements of inline SVG (SVG 2, section
//! 12.3): each is laid out in a box of its own, after the page, because the
//! box of an outer `svg` is a replaced one that layout does not look into.
//! Paint puts it where the element is (`div-paint`, `svg/embedded.rs`), and
//! the hit map and the rectangles follow.

use std::collections::HashMap;
use std::rc::Rc;
use std::sync::Arc;

use div_dom::{Namespace, NodeId, OverriddenStyle};
use div_geometry::{LayoutUnit, Length};
use div_layout::{ConstraintSpace, Fragment};
use div_paint::SvgHtml;
use div_style::{Containment, Display, SvgReference, Transform2D};

use crate::{Engine, WorldTransform};

#[derive(Default)]
pub(crate) struct SvgHtmlLayout {
    /// The `foreignObject` elements inside an `svg`, outer ones first.
    nodes: Vec<NodeId>,
    boxes: Rc<SvgHtml>,
}

/// The elements whose HTML is laid out, with the box of each.
pub(crate) fn boxes_in<'a>(
    document: &div_dom::Document,
    html: &'a SvgHtml,
    svg: &Fragment,
) -> Vec<(NodeId, &'a Fragment, WorldTransform)> {
    let mut boxes: Vec<_> = html
        .iter()
        .filter(|(node, _)| outer_svg(document, **node) == Some(svg.node_id))
        .filter_map(|(node, fragment)| {
            let place = div_paint::svg_html_transform(document, svg, *node)?;
            Some((*node, &**fragment, WorldTransform::affine(place)))
        })
        .collect();
    // Later ones lie above. Identifiers are reused, so their order is not
    // that of the document.
    boxes.sort_by_cached_key(|(node, ..)| place_in_tree(document, *node));
    boxes
}

fn place_in_tree(document: &div_dom::Document, mut node: NodeId) -> Vec<usize> {
    let mut place = Vec::new();
    loop {
        let parent = document.node(node).parent;
        if parent.is_none() {
            break;
        }
        let index = document.children(parent).position(|child| child == node);
        place.push(index.unwrap_or(0));
        node = parent;
    }
    place.reverse();
    place
}

/// The outermost `svg` around `node` with nothing but SVG between.
fn outer_svg(document: &div_dom::Document, node: NodeId) -> Option<NodeId> {
    let mut outer = None;
    let mut current = document.node(node).parent;
    while !current.is_none() && document.node(current).namespace == Namespace::Svg {
        if document.node(current).local_name() == Some("svg") {
            outer = Some(current);
        }
        current = document.node(current).parent;
    }
    outer
}

fn find(fragment: &Fragment, node: NodeId) -> Option<&Fragment> {
    if fragment.node_id == node {
        return Some(fragment);
    }
    fragment.children.iter().find_map(|child| find(child, node))
}

impl Engine {
    /// The box of `node`, on the page or in a `foreignObject`.
    pub(crate) fn laid_out_box(&self, node: NodeId) -> Option<&Fragment> {
        find(self.layout_of(node)?, node)
    }

    /// The layout `node` is in: that of the page or of a `foreignObject`.
    pub(crate) fn layout_of(&self, node: NodeId) -> Option<&Arc<Fragment>> {
        self.svg_html_around(node)
            .and_then(|html| self.svg_html.boxes.get(&html))
            .or(self.latest_fragment.as_ref())
    }

    /// Where the layout `node` is in starts on the page.
    pub(crate) fn layout_world(&self, node: NodeId) -> WorldTransform {
        self.svg_html_around(node)
            .and_then(|html| self.hit_map().worlds.get(&html).copied())
            .unwrap_or(WorldTransform::IDENTITY)
    }

    /// The nearest `foreignObject` with a box around `node`, or `node`.
    pub(crate) fn svg_html_around(&self, node: NodeId) -> Option<NodeId> {
        if self.svg_html.boxes.is_empty() {
            return None;
        }
        let mut current = node;
        while !current.is_none() {
            if self.svg_html.boxes.contains_key(&current) {
                return Some(current);
            }
            current = self.document.node(current).parent;
        }
        None
    }

    /// The layouts of the page: its own, and those of the HTML in SVG, with
    /// the place each starts at.
    pub(crate) fn layouts(&self) -> impl Iterator<Item = (&Fragment, WorldTransform)> {
        let page = self.latest_fragment.as_deref();
        page.map(|page| (page, WorldTransform::IDENTITY))
            .into_iter()
            .chain(
                self.svg_html
                    .boxes
                    .iter()
                    .filter_map(|(node, html)| Some((&**html, *self.hit_map().worlds.get(node)?))),
            )
    }

    /// Bring the scrollable areas in SVG's HTML up to date after a change of
    /// a transform. Returns whether that takes a layout.
    pub(crate) fn svg_html_overflow_changed(&self) -> bool {
        self.svg_html.boxes.values().any(|html| {
            let mut html = Fragment::clone(html);
            let update = div_layout::refresh_fragment_overflow(&self.document, &mut html);
            update.requires_layout || update.transforms_changed || update.ranges_changed
        })
    }

    pub(crate) fn svg_html_boxes(&self) -> Rc<SvgHtml> {
        self.svg_html.boxes.clone()
    }

    /// Whether `node` is a `foreignObject` with a box.
    pub(crate) fn has_svg_html_box(&self, node: NodeId) -> bool {
        self.svg_html.boxes.contains_key(&node)
    }

    pub(crate) fn set_svg_html_nodes(&mut self, mut nodes: Vec<NodeId>) {
        let depth = |mut node: NodeId| {
            let mut depth = 0;
            while !node.is_none() {
                depth += 1;
                node = self.document.node(node).parent;
            }
            depth
        };
        nodes.sort_by_cached_key(|node| depth(*node));
        self.svg_html.nodes = nodes;
    }

    /// Make each `foreignObject` a block that holds every box in it. Its
    /// transform and effects are those of an SVG element, which paint applies
    /// around the box.
    pub(crate) fn use_svg_html_styles(&mut self) -> Vec<(NodeId, OverriddenStyle)> {
        let nodes = self.svg_html.nodes.clone();
        let used = nodes.into_iter().map(|node| {
            let overridden = self.document.override_used_style(node, |style| {
                if style.display != Display::None {
                    style.display = Display::Block;
                }
                style.contain |= Containment::LAYOUT;
                style.min_width = Length::auto();
                style.min_height = Length::auto();
                style.max_width = Length::none();
                style.max_height = Length::none();
                style.margin_top = Length::px(0.0);
                style.margin_right = Length::px(0.0);
                style.margin_bottom = Length::px(0.0);
                style.margin_left = Length::px(0.0);
                style.transform = Transform2D::IDENTITY;
                style.native_transform = None;
                style.transform_matrix = None;
                style.own_transform = None;
                style.establishes_transform_containing_block = false;
                style.will_change_transform = false;
                style.opacity = 1.0;
                style.reset_effects();
                style.clip_path = SvgReference::None;
                style.clip_path_inset = None;
                style.mask_image = SvgReference::None;
                style.mask_layers.clear();
                style.filter_blur = 0.0;
                style.filter_grayscale = 0.0;
            });
            (node, overridden)
        });
        used.collect()
    }

    pub(crate) fn restore_svg_html_styles(&mut self, used: Vec<(NodeId, OverriddenStyle)>) {
        for (node, overridden) in used {
            self.document.restore_used_style(node, overridden);
        }
    }

    /// Lay the HTML in SVG out, now that `page` says how large each outer
    /// `svg` is.
    pub(crate) fn lay_out_svg_html(&mut self, page: &Fragment) {
        let mut boxes: SvgHtml = HashMap::new();
        for node in self.svg_html.nodes.clone() {
            let document = &self.document;
            let Some(svg) = outer_svg(document, node) else {
                continue;
            };
            // An `svg` can be in the HTML of another one.
            let around =
                find(page, svg).or_else(|| boxes.values().find_map(|fragment| find(fragment, svg)));
            let viewport = around.and_then(|svg| div_paint::svg_html_viewport(document, svg, node));
            let Some((width, height)) = viewport else {
                continue;
            };
            let style = &document.node(node).style;
            let space = ConstraintSpace::for_root_with_writing_direction(
                LayoutUnit::from_f64(f64::from(width) * document.zoom()),
                LayoutUnit::from_f64(f64::from(height) * document.zoom()),
                style.direction.writing_direction(style.writing_mode),
            );
            // Layout then takes `width` and `height` for the whole box, as
            // for a `rect` (`html-own-box` in `svg-embedded-v1`).
            self.document.node_mut(node).is_svg_foreign_object = true;
            let fragment = div_layout::block_layout(&self.document, node, &space);
            self.document.node_mut(node).is_svg_foreign_object = false;
            boxes.insert(node, Arc::new(fragment));
        }
        self.svg_html.boxes = Rc::new(boxes);
    }
}
