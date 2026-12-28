//! The bounds of SVG elements, which effects need: an element's fill box is
//! its reference box, and layers are bounded by what is drawn in them.

use div_style::{SvgPaintValue, SvgReference, Visibility};
use div_svg::length::Axis;
use div_svg::marker::marker_positions;
use div_svg::transform::Matrix;
use div_svg::viewport::NestedViewport;
use div_svg::{Point, Rect};

use skia_safe::Rect as SkRect;

use crate::effects::element_filter;

use super::style::{resolve, Viewport};
use super::{Element, Kind, Painter};

#[derive(Clone, Copy, PartialEq)]
enum Bounds {
    /// The geometry alone, as `getBBox` gives it.
    Fill,
    /// With strokes outset by half their width, and markers.
    Visual,
    /// The visual rects of what is drawn, each enclosed in integers in its
    /// own user space.
    Drawable,
}

impl<'a> Painter<'a> {
    /// An element's fill box in its own user space.
    pub(super) fn fill_box(&self, element: &Element<'a>, viewport: Viewport) -> Option<Rect> {
        self.bounds(element, viewport, Bounds::Fill)
    }

    pub(super) fn visual_rect(&self, element: &Element<'a>, viewport: Viewport) -> Option<Rect> {
        self.bounds(element, viewport, Bounds::Visual)
    }

    pub(super) fn drawable_rect(&self, element: &Element<'a>, viewport: Viewport) -> Option<Rect> {
        self.bounds(element, viewport, Bounds::Drawable)
    }

    fn bounds(&self, element: &Element<'a>, viewport: Viewport, kind: Bounds) -> Option<Rect> {
        let bounds = self.unfiltered_bounds(element, viewport, kind)?;
        if kind != Bounds::Drawable || self.source.shows_only_children(element.node) {
            return Some(bounds);
        }
        let Some(filter) = element_filter(self.source.style(element.node)) else {
            return Some(bounds);
        };
        let reach = filter.compute_fast_bounds(SkRect::from_xywh(
            bounds.x,
            bounds.y,
            bounds.width,
            bounds.height,
        ));
        Some(Rect::new(
            reach.left,
            reach.top,
            reach.width(),
            reach.height(),
        ))
    }

    fn unfiltered_bounds(
        &self,
        element: &Element<'a>,
        viewport: Viewport,
        kind: Bounds,
    ) -> Option<Rect> {
        let _visit = self.limits.visit()?;
        match self.kind(element.node) {
            Kind::Nothing => None,
            Kind::Group => self.children_bounds(element, viewport, kind),
            Kind::Viewport => {
                let nested = self.nested_viewport(element.node, viewport)?;
                self.viewport_bounds(element, &nested, kind)
            }
            Kind::Use => self.with_instance(element, |target| {
                if matches!(self.source.name(target.node), "svg" | "symbol") {
                    let nested = self.instance_viewport(element.node, target.node, viewport)?;
                    self.viewport_bounds(target, &nested, kind)
                } else {
                    let bounds = self.bounds(target, viewport, kind)?;
                    Some(map_rect(
                        &self.local_transform(target.node, viewport),
                        bounds,
                    ))
                }
            })?,
            Kind::Text => self.text_bounds(element, viewport, kind != Bounds::Fill),
            Kind::Shape => self.shape_bounds(element, viewport, kind),
            Kind::Image => {
                let rect = self.source.image_box(element.node, viewport);
                if kind != Bounds::Drawable {
                    return Some(rect);
                }
                (self.image_draws(element, viewport) != Some(0)).then(|| enclosing(rect))
            }
            Kind::Html if element.instance => None,
            Kind::Html => {
                let rect = self.source.html_box(element.node, viewport);
                if kind != Bounds::Drawable {
                    return Some(rect);
                }
                // What overflows is drawn too.
                self.clips(element.node).then(|| enclosing(rect))
            }
        }
    }

    /// The children's bounds united in their parent's user space.
    fn children_bounds(
        &self,
        element: &Element<'a>,
        viewport: Viewport,
        kind: Bounds,
    ) -> Option<Rect> {
        self.rendered_children(element)
            .iter()
            .filter_map(|child| {
                let bounds = self.bounds(child, viewport, kind)?;
                Some(map_rect(
                    &self.local_transform(child.node, viewport),
                    bounds,
                ))
            })
            .reduce(union)
    }

    fn viewport_bounds(
        &self,
        element: &Element<'a>,
        nested: &NestedViewport,
        kind: Bounds,
    ) -> Option<Rect> {
        let (width, height) = nested.content_size();
        self.children_bounds(element, Viewport { width, height }, kind)
            .map(|bounds| map_rect(&nested.content_transform(), bounds))
    }

    fn shape_bounds(
        &self,
        element: &Element<'a>,
        viewport: Viewport,
        kind: Bounds,
    ) -> Option<Rect> {
        let bbox = self.geometry(element.node, viewport).bbox;
        if kind == Bounds::Fill {
            return Some(bbox);
        }
        if kind == Bounds::Drawable && self.draws(element, viewport) == 0 {
            return None;
        }
        let half = if *element.props.stroke == SvgPaintValue::None {
            0.0
        } else {
            self.stroke_width(element, viewport) / 2.0
        };
        let mut rect = Rect::new(
            bbox.x - half,
            bbox.y - half,
            bbox.width + 2.0 * half,
            bbox.height + 2.0 * half,
        );
        if let Some(markers) = self.marker_bounds(element, viewport) {
            rect = union(rect, markers);
        }
        if kind == Bounds::Visual {
            return Some(rect);
        }
        Some(enclosing(rect))
    }

    pub(super) fn stroke_width(&self, element: &Element<'a>, viewport: Viewport) -> f32 {
        resolve(
            element.props.stroke_width,
            Axis::Other,
            &self.source.context(element.node, viewport),
        )
    }

    /// The union of a shape's markers' rects in its user space: each
    /// marker's viewport, or its content's visual rect when its overflow is
    /// visible.
    fn marker_bounds(&self, element: &Element<'a>, viewport: Viewport) -> Option<Rect> {
        if !has_markers(element) {
            return None;
        }
        let segments = self.marker_segments(element.node, viewport)?;
        let context = self.source.context(element.node, viewport);
        let stroke_width = self.stroke_width(element, viewport);
        marker_positions(&segments)
            .iter()
            .filter_map(|position| {
                let marker = self.marker(element, position.kind)?;
                let attributes = self.marker_attributes(marker.node);
                let placement = attributes.place(position, stroke_width, &context)?;
                let _reference = self.limits.follow_from_vertex()?;
                let rect = if self.clips(marker.node) {
                    placement.viewport
                } else {
                    let size = Viewport::of(attributes.view_box.unwrap_or(placement.viewport));
                    self.active.borrow_mut().push(marker.node);
                    let content = self.children_bounds(&marker, size, Bounds::Visual);
                    self.active.borrow_mut().pop();
                    map_rect(&placement.content_transform, content?)
                };
                Some(map_rect(&placement.transform, rect))
            })
            .reduce(union)
    }

    /// How many drawing operations a shape records: a fill and a stroke,
    /// each when it paints.
    pub(super) fn draws(&self, element: &Element<'a>, viewport: Viewport) -> usize {
        let props = &element.props;
        if *props.visibility != Visibility::Visible || self.geometry(element.node, viewport).empty {
            return 0;
        }
        let stroke =
            *props.stroke != SvgPaintValue::None && self.stroke_width(element, viewport) > 0.0;
        usize::from(*props.fill != SvgPaintValue::None) + usize::from(stroke)
    }

    /// The drawing operations an element under an opacity effect records in
    /// the effect's own transform space, or `None` when it records anything
    /// else: a transform, a viewport, a nested effect, a paint server's
    /// shader or a marker.
    pub(super) fn single_space_draws(
        &self,
        element: &Element<'a>,
        viewport: Viewport,
    ) -> Option<usize> {
        let _visit = self.limits.visit()?;
        match self.kind(element.node) {
            Kind::Nothing => Some(0),
            Kind::Viewport | Kind::Text | Kind::Html => None,
            Kind::Image => self.image_draws(element, viewport),
            Kind::Group => self
                .rendered_children(element)
                .iter()
                .map(|child| self.plain_draws(child, viewport))
                .sum(),
            Kind::Use => match self.with_instance(element, |target| {
                if matches!(self.source.name(target.node), "svg" | "symbol") {
                    None
                } else {
                    self.plain_draws(target, viewport)
                }
            }) {
                Some(draws) => draws,
                None => Some(0),
            },
            Kind::Shape => {
                let server = |paint: &SvgPaintValue| matches!(paint, SvgPaintValue::Server(_));
                let props = &element.props;
                let plain =
                    !server(props.fill) && !server(props.stroke) && !self.takes_markers(element);
                plain.then(|| self.draws(element, viewport))
            }
        }
    }

    /// [`Painter::single_space_draws`] of a child, which must have no
    /// transform or effect of its own.
    fn plain_draws(&self, element: &Element<'a>, viewport: Viewport) -> Option<usize> {
        let style = self.source.style(element.node);
        if self.source.shows_only_children(element.node) {
            return self.single_space_draws(element, viewport);
        }
        let plain = self.local_transform(element.node, viewport) == Matrix::IDENTITY
            && style.opacity >= 1.0
            && element_filter(style).is_none()
            && style.clip_path == SvgReference::None
            && style.mask_image == SvgReference::None;
        if plain {
            self.single_space_draws(element, viewport)
        } else {
            None
        }
    }

    fn takes_markers(&self, element: &Element<'a>) -> bool {
        has_markers(element)
            && matches!(
                self.source.name(element.node),
                "path" | "line" | "polyline" | "polygon"
            )
    }
}

pub(super) fn has_markers(element: &Element) -> bool {
    [
        element.props.marker_start,
        element.props.marker_mid,
        element.props.marker_end,
    ]
    .into_iter()
    .any(|marker| *marker != SvgReference::None)
}

/// The smallest rectangle of whole units around `rect`.
fn enclosing(rect: Rect) -> Rect {
    let (x, y) = (rect.x.floor(), rect.y.floor());
    Rect::new(
        x,
        y,
        (rect.x + rect.width).ceil() - x,
        (rect.y + rect.height).ceil() - y,
    )
}

pub(super) fn union(a: Rect, b: Rect) -> Rect {
    let x = a.x.min(b.x);
    let y = a.y.min(b.y);
    Rect::new(
        x,
        y,
        (a.x + a.width).max(b.x + b.width) - x,
        (a.y + a.height).max(b.y + b.height) - y,
    )
}

/// The axis-aligned bounds of `rect` mapped by `matrix`.
pub(super) fn map_rect(matrix: &Matrix, rect: Rect) -> Rect {
    let corners = [
        (rect.x, rect.y),
        (rect.x + rect.width, rect.y),
        (rect.x, rect.y + rect.height),
        (rect.x + rect.width, rect.y + rect.height),
    ]
    .map(|(x, y)| matrix.map(Point::new(x, y)));
    let min = |of: fn(&Point) -> f32| corners.iter().map(of).fold(f32::INFINITY, f32::min);
    let max = |of: fn(&Point) -> f32| corners.iter().map(of).fold(f32::NEG_INFINITY, f32::max);
    let (x, y) = (min(|p| p.x), min(|p| p.y));
    Rect::new(x, y, max(|p| p.x) - x, max(|p| p.y) - y)
}
