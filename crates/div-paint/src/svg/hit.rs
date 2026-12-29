//! Which SVG element is at a point (SVG 2, section 16.6, pointer events).

use div_dom::{Document, NodeId};
use div_geometry::PhysicalOffset;
use div_layout::Fragment;
use div_style::{PointerEvents, SvgPaintValue, Visibility};
use div_svg::geometry::{contains_in_fill, contains_in_stroke};
use div_svg::transform::Matrix;
use div_svg::viewport::NestedViewport;
use div_svg::{Point, Rect};

use super::bounds::map_rect;
use super::outer_clip::{in_rounded_box, OuterClip};
use super::style::{fill_rule, stroke_style, Props, Source, Viewport};
use super::{root, Element, Kind, Painter};

/// The topmost element inside an outer `svg` that a pointer at (`x`, `y`)
/// hits: a shape whose painted fill or stroke is there, or the `use` that
/// shows it. The point and `offset`, where `fragment` is, are in layout
/// pixels. `None` leaves the hit to the `svg` itself.
pub fn svg_element_at(
    doc: &Document,
    fragment: &Fragment,
    offset: PhysicalOffset,
    x: f32,
    y: f32,
) -> Option<NodeId> {
    top_at(&Painter::new(Source { doc }), fragment, offset, x, y)
}

fn top_at(
    painter: &Painter,
    fragment: &Fragment,
    offset: PhysicalOffset,
    x: f32,
    y: f32,
) -> Option<NodeId> {
    let source = painter.source;
    if !source.conditions_hold(fragment.node_id) {
        return None;
    }
    let root = root(source, fragment, offset)?;
    if !root.clip.contains(Point::new(x, y)) {
        return None;
    }
    // Chromium hits nothing outside rounded corners once an axis is clipped,
    // even where that clip leaves something to see (`radius-clip-x`).
    let style = &source.doc.node(fragment.node_id).style;
    if !matches!(root.clip, OuterClip::None)
        && !in_rounded_box(style, fragment, offset, Point::new(x, y))
    {
        return None;
    }
    let element = Element {
        node: fragment.node_id,
        props: Props::own(source.style(fragment.node_id)),
        instance: false,
    };
    let point = Point::new(x - root.origin.0 as f32, y - root.origin.1 as f32);
    painter.child_at(&element, &root.transform, root.viewport, point)
}

/// Whether the content of the `foreignObject` `html` can be hit at a point of
/// the outer `svg`'s border box, `fragment`: it is not clipped away there, and
/// no SVG element lies above.
pub fn svg_html_is_open_at(
    doc: &Document,
    fragment: &Fragment,
    html: NodeId,
    x: f32,
    y: f32,
) -> bool {
    let painter = Painter::new(Source { doc });
    painter.open_html.set(Some(html));
    top_at(&painter, fragment, PhysicalOffset::zero(), x, y) == Some(html)
}

/// Where an element inside an outer `svg` is.
pub(super) struct Place<'a> {
    painter: Painter<'a>,
    element: Element<'a>,
    /// From its user space to the `svg`'s border box.
    pub ctm: Matrix,
    /// The viewport it is in.
    pub viewport: Viewport,
}

impl<'a> Place<'a> {
    /// `None` for an element that is not rendered where it is. `fragment` is
    /// the box of the outer `svg`.
    pub fn of(doc: &'a Document, fragment: &Fragment, node: NodeId) -> Option<Self> {
        let source = Source { doc };
        let root = root(source, fragment, PhysicalOffset::zero())?;
        let painter = Painter::new(source);
        let mut path = vec![node];
        loop {
            let parent = doc.node(*path.last()?).parent;
            if parent.is_none() {
                return None;
            }
            if parent == fragment.node_id {
                break;
            }
            path.push(parent);
        }
        let (mut ctm, mut viewport) = (root.transform, root.viewport);
        let mut element = Element {
            node: fragment.node_id,
            props: Props::own(source.style(fragment.node_id)),
            instance: false,
        };
        for step in path.into_iter().rev() {
            element = painter
                .rendered_children(&element)
                .into_iter()
                .find(|child| child.node == step)?;
            ctm = ctm.then_apply(&painter.local_transform(step, viewport));
            if step == node {
                break;
            }
            match painter.kind(step) {
                Kind::Group => {}
                Kind::Viewport => {
                    let nested = painter.nested_viewport(step, viewport)?;
                    let (width, height) = nested.content_size();
                    ctm = ctm.then_apply(&nested.content_transform());
                    viewport = Viewport { width, height };
                }
                Kind::Use | Kind::Shape | Kind::Text | Kind::Image | Kind::Html | Kind::Nothing => {
                    return None
                }
            }
        }
        Some(Self {
            painter,
            element,
            ctm,
            viewport,
        })
    }
}

/// The bounds of an element's geometry inside an outer `svg`, in the
/// coordinates of the `svg`'s border box, `fragment`. `None` for an element
/// that is not rendered where it is.
pub fn svg_element_rect(doc: &Document, fragment: &Fragment, node: NodeId) -> Option<Rect> {
    if (Source { doc }).shows_only_children(node) {
        return None;
    }
    let place = Place::of(doc, fragment, node)?;
    let bounds = place.painter.fill_box(&place.element, place.viewport);
    // A container with nothing in it is an empty box at its origin
    // (`boxes-empty` in `svg-embedded-v1`).
    let is_container = matches!(place.painter.kind(node), Kind::Group | Kind::Use);
    let bounds = bounds.or(is_container.then(Rect::default))?;
    Some(map_rect(&place.ctm, bounds))
}

pub(super) fn contains(rect: Rect, point: Point) -> bool {
    point.x >= rect.x
        && point.x < rect.x + rect.width
        && point.y >= rect.y
        && point.y < rect.y + rect.height
}

impl<'a> Painter<'a> {
    /// The last child painted at the point, which is in the outermost space;
    /// `ctm` maps the parent's user space to it.
    fn child_at(
        &self,
        parent: &Element<'a>,
        ctm: &Matrix,
        viewport: Viewport,
        point: Point,
    ) -> Option<NodeId> {
        self.rendered_children(parent)
            .iter()
            .rev()
            .find_map(|child| self.at(child, ctm, viewport, point))
    }

    fn at(
        &self,
        element: &Element<'a>,
        parent: &Matrix,
        viewport: Viewport,
        point: Point,
    ) -> Option<NodeId> {
        let _visit = self.limits.visit()?;
        let node = element.node;
        let ctm = parent.then_apply(&self.local_transform(node, viewport));
        let kind = self.kind(node);
        if matches!(kind, Kind::Nothing) || self.clipped_out(element, &ctm, viewport, point) {
            return None;
        }
        match kind {
            Kind::Nothing | Kind::Text => None,
            Kind::Group => self.child_at(element, &ctm, viewport, point),
            Kind::Viewport => {
                let nested = self.nested_viewport(node, viewport)?;
                self.in_viewport(element, &nested, &ctm, point)
            }
            Kind::Use => self
                .with_instance(element, |target| {
                    if matches!(self.source.name(target.node), "svg" | "symbol") {
                        let nested = self.instance_viewport(node, target.node, viewport)?;
                        self.in_viewport(target, &nested, &ctm, point)
                    } else {
                        self.at(target, &ctm, viewport, point)
                    }
                })?
                .map(|_| node),
            Kind::Image => {
                let rect = self.source.image_box(node, viewport);
                self.image_takes(element, rect, ctm.inverse()?.map(point))
                    .then_some(node)
            }
            Kind::Html if element.instance => None,
            Kind::Html if self.open_html.get() == Some(node) => Some(node),
            Kind::Html => {
                let rect = self.source.html_box(node, viewport);
                self.box_contains(element, rect, ctm.inverse()?.map(point))
                    .then_some(node)
            }
            Kind::Shape => self
                .shape_contains(element, viewport, ctm.inverse()?.map(point))
                .then_some(node),
        }
    }

    fn in_viewport(
        &self,
        element: &Element<'a>,
        nested: &NestedViewport,
        ctm: &Matrix,
        point: Point,
    ) -> Option<NodeId> {
        if self.clips(element.node) && !contains(nested.viewport, ctm.inverse()?.map(point)) {
            return None;
        }
        let (width, height) = nested.content_size();
        self.child_at(
            element,
            &ctm.then_apply(&nested.content_transform()),
            Viewport { width, height },
            point,
        )
    }

    /// Whether the element's `clip-path` keeps the point out. A clip that is
    /// not a path, which needs a mask to paint, is not looked at.
    fn clipped_out(
        &self,
        element: &Element<'a>,
        ctm: &Matrix,
        viewport: Viewport,
        point: Point,
    ) -> bool {
        if self.source.shows_only_children(element.node) {
            return false;
        }
        let reference = &self.source.style(element.node).clip_path;
        let Some(clip) = self.clip_path(reference, viewport, &mut Vec::new()) else {
            return false;
        };
        let reference_box = self.fill_box(element, viewport).unwrap_or_default();
        match (clip.path_based_clip(reference_box), ctm.inverse()) {
            (Some(path), Some(inverse)) => {
                let point = inverse.map(point);
                !path.contains((point.x, point.y))
            }
            _ => false,
        }
    }

    /// `pointer-events: auto` is `visiblePainted`: the fill and the stroke
    /// count where the element is visible and they are not `none`.
    fn shape_contains(&self, element: &Element<'a>, viewport: Viewport, point: Point) -> bool {
        let props = &element.props;
        let style = self.source.style(element.node);
        if *props.visibility != Visibility::Visible || style.pointer_events == PointerEvents::None {
            return false;
        }
        let shape = self.geometry(element.node, viewport);
        if shape.empty {
            return false;
        }
        (*props.fill != SvgPaintValue::None
            && contains_in_fill(&shape.path, point, fill_rule(*props.fill_rule)))
            || (*props.stroke != SvgPaintValue::None
                && contains_in_stroke(
                    &shape.path,
                    point,
                    &stroke_style(props, &self.source.context(element.node, viewport)),
                ))
    }
}

#[cfg(test)]
mod tests {
    use super::super::image::SvgImage;
    use super::*;

    /// Ten levels that each show the one before ten times, and a chain longer
    /// than a stack is deep: a hit test ends, and finds what lies above and
    /// below them.
    #[test]
    fn hit_tests_end_in_references_that_multiply() {
        let mut content = String::from("<rect id='below' width='20' height='20'/><defs>");
        content += "<g id='g0' clip-path='url(#c)'><rect width='1' height='1'/></g>";
        content += "<clipPath id='c'><rect width='1' height='1'/></clipPath>";
        for level in 0..10 {
            let uses = format!("<use href='#g{level}'/>").repeat(10);
            content += &format!("<g id='g{}'>{uses}</g>", level + 1);
        }
        for link in 0..20_000 {
            content += &format!("<use id='u{link}' href='#u{}'/>", link + 1);
        }
        content += "</defs><use href='#g10'/><use href='#u0'/>\
                    <rect id='above' y='10' width='20' height='10'/>";
        let text = format!("<svg xmlns='http://www.w3.org/2000/svg'>{content}</svg>");
        let file = SvgImage::read(text.as_bytes()).unwrap();
        let source = Source {
            doc: file.document(),
        };
        let root = source.children(file.document().root()).next().unwrap();
        let hit = |y| {
            let element = Element {
                node: root,
                props: Props::own(source.style(root)),
                instance: false,
            };
            let viewport = Viewport {
                width: 20.0,
                height: 20.0,
            };
            Painter::new(source)
                .child_at(&element, &Matrix::IDENTITY, viewport, Point::new(10.0, y))
                .and_then(|node| source.attribute(node, "id"))
        };
        assert_eq!(hit(15.0), Some("above"));
        assert_eq!(hit(5.0), Some("below"));
    }
}
