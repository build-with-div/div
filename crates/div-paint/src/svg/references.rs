//! What SVG elements refer to by `id`: paint servers, `clipPath`, `mask` and
//! `marker` elements, resolved to the types `div-svg` paints with.

use std::sync::Arc;

use div_dom::NodeId;
use div_style::{SvgMaskType, SvgReference, Visibility};
use div_svg::clip::{ClipChild, ClipContent, ClipPath, ClipPathUnits, ClipReference};
use div_svg::length::{Axis, LengthContext};
use div_svg::marker::{
    marker_positions, MarkerAttributes, MarkerKind, MarkerPosition, MarkerUnits, Orient,
};
use div_svg::mask::{Mask, MaskAttributes, MaskType};
use div_svg::paint::{clip_viewport, to_sk_matrix, SvgPaintStyle};
use div_svg::paint_server::{
    gradient_stops, parse_stop_offset, GradientAttributes, GradientKind, PaintServer,
    PatternAttributes, SpreadMethod, Units,
};
use div_svg::path_data::Segment;
use div_svg::shapes::parse_points;
use div_svg::transform::{parse_transform_list, Matrix};
use div_svg::use_element::UseAttributes;
use div_svg::viewport::{is_empty_view_box, parse_view_box};
use div_svg::{PathData, Point};
use skia_safe::{Color4f, Picture, PictureRecorder, Rect as SkRect};

use crate::damage::{register_picture, ChunkScope};

use super::bounds::has_markers;
use super::limits::{MAX_EFFECT_NESTING, MAX_NESTING};
use super::style::{color4f, fill_rule, shape_rendering, svg_length, Props, Viewport};
use super::{Canvas, Element, Painter, Space};

/// The bounds of a recording whose content may be anywhere in user space. A
/// picture whose bounds lie outside the clip is not drawn at all, so they hold
/// every coordinate that means something in single precision, and their size
/// still fits 32 bits.
const ANYWHERE: SkRect = SkRect {
    left: -1e9,
    top: -1e9,
    right: 1e9,
    bottom: 1e9,
};

impl<'a> Painter<'a> {
    /// Where a `use` puts what it shows, from its geometry properties.
    pub(super) fn use_attributes(&self, node: NodeId, viewport: Viewport) -> UseAttributes {
        let style = self.source.style(node);
        let context = self.source.context(node, viewport);
        UseAttributes {
            x: svg_length(&style.svg_x, Axis::Horizontal, &context),
            y: svg_length(&style.svg_y, Axis::Vertical, &context),
            width: svg_length(&style.width, Axis::Horizontal, &context),
            height: svg_length(&style.height, Axis::Vertical, &context),
        }
    }

    /// A resource element, which inherits from its own parent.
    fn resource(&self, node: NodeId) -> Element<'a> {
        Element {
            node,
            props: Props::own(self.source.style(node)),
            instance: false,
        }
    }

    /// The paint server `href` names, for a shape in `space`.
    pub(super) fn server(
        &self,
        href: &str,
        element: &Element<'a>,
        space: Space,
    ) -> Option<Arc<PaintServer>> {
        let node = self.by_id(href.strip_prefix('#')?)?;
        if !self.may_nest(node) {
            return None;
        }
        let context = self.source.context(element.node, space.viewport);
        Some(Arc::new(match self.source.name(node) {
            "linearGradient" | "radialGradient" => {
                PaintServer::Gradient(self.gradient(node).resolve(&context))
            }
            "pattern" if self.source.conditions_hold(node) => {
                self.limits.spend_layer();
                let _reference = self.limits.follow(1)?;
                let attributes = self.pattern(node);
                self.active.borrow_mut().push(node);
                let pattern = attributes.resolve(&context, |content: &NodeId| {
                    self.record(None, *content, space.viewport)
                });
                self.active.borrow_mut().pop();
                PaintServer::Pattern(pattern)
            }
            _ => return None,
        }))
    }

    /// A gradient's attributes, with those it takes from the gradient its
    /// `href` names.
    fn gradient(&self, node: NodeId) -> GradientAttributes {
        let (node, templates) = self.templates(node, |name| {
            matches!(name, "linearGradient" | "radialGradient")
        });
        let mut attributes = self.own_gradient(node);
        for node in templates {
            let referenced = attributes;
            attributes = self.own_gradient(node);
            attributes.inherit(&referenced);
        }
        attributes
    }

    fn pattern(&self, node: NodeId) -> PatternAttributes<NodeId> {
        let (node, templates) = self.templates(node, |name| name == "pattern");
        let mut attributes = self.own_pattern(node);
        for node in templates {
            let referenced = attributes;
            attributes = self.own_pattern(node);
            attributes.inherit(&referenced);
        }
        attributes
    }

    /// The paint servers `node` takes attributes from, each named by the
    /// `href` of the one before: the last one, then those before it up to
    /// `node` itself. They end at an element of another kind and at one that
    /// was followed already.
    fn templates(
        &self,
        node: NodeId,
        kind: impl Fn(&str) -> bool,
    ) -> (NodeId, impl Iterator<Item = NodeId>) {
        let mut last = node;
        let mut before = Vec::new();
        while before.len() < MAX_NESTING || super::limits::off("nest") {
            let target = self
                .source
                .href(last)
                .and_then(|id| self.by_id(id))
                .filter(|target| {
                    *target != last && !before.contains(target) && kind(self.source.name(*target))
                });
            if target.is_none() || self.limits.follow(1).is_none() {
                break;
            }
            before.push(last);
            last = target.unwrap_or(last);
        }
        (last, before.into_iter().rev())
    }

    fn own_gradient(&self, node: NodeId) -> GradientAttributes {
        let kind = if self.source.name(node) == "linearGradient" {
            GradientKind::Linear
        } else {
            GradientKind::Radial
        };
        let length = |name| self.source.length(node, name);
        let stops: Vec<_> = self
            .source
            .children(node)
            .filter(|child| self.source.name(*child) == "stop")
            .map(|stop| {
                let style = self.source.style(stop);
                let color = color4f(style.stop_color.resolve(&style.color));
                let alpha = color.a * style.stop_opacity.clamp(0.0, 1.0);
                (
                    self.source
                        .attribute(stop, "offset")
                        .map_or(0.0, parse_stop_offset),
                    Color4f::new(color.r, color.g, color.b, alpha),
                )
            })
            .collect();
        self.limits.spend(stops.len());
        GradientAttributes {
            units: self
                .source
                .attribute(node, "gradientUnits")
                .and_then(Units::parse),
            transform: self
                .source
                .attribute(node, "gradientTransform")
                .and_then(parse_transform_list),
            spread: self
                .source
                .attribute(node, "spreadMethod")
                .and_then(SpreadMethod::parse),
            stops: (!stops.is_empty()).then(|| gradient_stops(stops)),
            x1: length("x1"),
            y1: length("y1"),
            x2: length("x2"),
            y2: length("y2"),
            cx: length("cx"),
            cy: length("cy"),
            r: length("r"),
            fx: length("fx"),
            fy: length("fy"),
            fr: length("fr"),
            ..GradientAttributes::new(kind)
        }
    }

    fn own_pattern(&self, node: NodeId) -> PatternAttributes<NodeId> {
        let length = |name| self.source.length(node, name);
        PatternAttributes {
            units: self
                .source
                .attribute(node, "patternUnits")
                .and_then(Units::parse),
            content_units: self
                .source
                .attribute(node, "patternContentUnits")
                .and_then(Units::parse),
            transform: self
                .source
                .attribute(node, "patternTransform")
                .and_then(parse_transform_list),
            x: length("x"),
            y: length("y"),
            width: length("width"),
            height: length("height"),
            view_box: self
                .source
                .attribute(node, "viewBox")
                .and_then(parse_view_box),
            preserve_aspect_ratio: self.source.preserve_aspect_ratio(node),
            content: self.source.children(node).next().map(|_| node),
        }
    }

    /// The children of a pattern or a mask, painted in their own user space.
    /// `outer` is the canvas the picture will be drawn on, if one is: its
    /// recording then knows the picture's draws.
    fn record(&self, outer: Option<&Canvas>, node: NodeId, viewport: Viewport) -> Picture {
        let mut recorder = PictureRecorder::new();
        let canvas: &Canvas = recorder.begin_recording(if super::limits::off("far") { SkRect::new(-1e5, -1e5, 1e5, 1e5) } else { ANYWHERE }, false);
        let chunks = outer.and_then(|outer| {
            ChunkScope::nested(outer.raw_tracking_target(), canvas.raw_tracking_target())
        });
        let space = Space {
            base: skia_safe::Matrix::new_identity(),
            to_host: Matrix::IDENTITY,
            viewport,
        };
        // Pictures in it are read at the size they have on the device.
        let place = self.place_scale.get();
        let outer_scale = self.recording_scale.get();
        self.recording_scale
            .set((outer_scale.0 * place.0, outer_scale.1 * place.1));
        let markers = self.marker_transforms.take();
        self.children(canvas, &self.resource(node), &Matrix::IDENTITY, space);
        self.marker_transforms.replace(markers);
        self.recording_scale.set(outer_scale);
        self.place_scale.set(place);
        let chunks = chunks.map(ChunkScope::finish);
        let picture = recorder
            .finish_recording_as_picture(None)
            .expect("a recording that was begun");
        if let Some(chunks) = chunks {
            register_picture(&picture, chunks);
        }
        picture
    }

    /// The mask a reference is to; `None` paints the element unmasked, which
    /// is also what a reference to nothing, back to itself or to a `mask`
    /// whose conditions do not hold does.
    pub(super) fn mask(
        &self,
        canvas: &Canvas,
        reference: &SvgReference,
        space: Space,
    ) -> Option<Mask<Picture>> {
        let node = self.referenced(reference, "mask")?;
        if !self.may_nest(node) || !self.source.conditions_hold(node) {
            return None;
        }
        self.limits.spend_layer();
        let _reference = self.limits.follow(1)?;
        let length = |name| self.source.length(node, name);
        let units = |name| self.source.attribute(node, name).and_then(Units::parse);
        let attributes = MaskAttributes {
            units: units("maskUnits"),
            content_units: units("maskContentUnits"),
            x: length("x"),
            y: length("y"),
            width: length("width"),
            height: length("height"),
            mask_type: Some(match self.source.style(node).mask_type {
                SvgMaskType::Luminance => MaskType::Luminance,
                SvgMaskType::Alpha => MaskType::Alpha,
            }),
        };
        self.active.borrow_mut().push(node);
        let content = self.record(Some(canvas), node, space.viewport);
        self.active.borrow_mut().pop();
        Some(attributes.resolve(&self.source.context(node, space.viewport), content))
    }

    /// The clip a reference is to, or `None` when it names no `clipPath`.
    pub(super) fn clip(&self, reference: &SvgReference, space: Space) -> Option<ClipPath> {
        self.clip_path(reference, space.viewport, &mut Vec::new())
    }

    pub(super) fn clip_path(
        &self,
        reference: &SvgReference,
        viewport: Viewport,
        chain: &mut Vec<NodeId>,
    ) -> Option<ClipPath> {
        let node = self.referenced(reference, "clipPath")?;
        if chain.len() >= MAX_EFFECT_NESTING && !super::limits::off("nest") || chain.contains(&node) {
            return None;
        }
        if !chain.is_empty() {
            self.limits.spend_layer();
        }
        let _reference = self.limits.follow(1)?;
        chain.push(node);
        let clip = self.resource(node);
        let children = self
            .source
            .children(node)
            .filter(|child| self.source.rendered(*child))
            .filter_map(|child| self.clip_child(&self.child(&clip, child, false), viewport, chain))
            .collect();
        let clip_path = self.clip_reference(node, viewport, chain);
        chain.pop();
        Some(ClipPath {
            units: self
                .source
                .attribute(node, "clipPathUnits")
                .map_or(ClipPathUnits::UserSpaceOnUse, ClipPathUnits::parse),
            transform: self.source.transform(node, viewport),
            children,
            clip_path,
        })
    }

    /// A reference from inside a clip: resolved, or present but naming
    /// nothing usable.
    fn clip_reference(
        &self,
        node: NodeId,
        viewport: Viewport,
        chain: &mut Vec<NodeId>,
    ) -> Option<ClipReference> {
        let reference = &self.source.style(node).clip_path;
        if *reference == SvgReference::None {
            return None;
        }
        Some(
            self.clip_path(reference, viewport, chain)
                .map_or(ClipReference::Unresolved, |clip| {
                    ClipReference::Resolved(Box::new(clip))
                }),
        )
    }

    /// A child of a `clipPath`: a shape, or a `use` that shows one directly.
    fn clip_child(
        &self,
        child: &Element<'a>,
        viewport: Viewport,
        chain: &mut Vec<NodeId>,
    ) -> Option<ClipChild> {
        let _visit = self.limits.visit()?;
        self.limits.spend(1);
        let transform = self.local_transform(child.node, viewport);
        let (content, transform) = match self.source.name(child.node) {
            "use" => self.with_instance(child, |target| {
                Some((
                    self.clip_shape(target, viewport)?,
                    transform.then_apply(&self.source.transform(target.node, viewport)),
                ))
            })??,
            "text" => (ClipContent::Unsupported, transform),
            _ => (self.clip_shape(child, viewport)?, transform),
        };
        Some(ClipChild {
            content,
            transform,
            clip_path: self.clip_reference(child.node, viewport, chain),
        })
    }

    fn clip_shape(&self, element: &Element<'a>, viewport: Viewport) -> Option<ClipContent> {
        if !self.source.is_shape(element.node) || *element.props.visibility != Visibility::Visible {
            return None;
        }
        let shape = self.geometry(element.node, viewport);
        Some(ClipContent::Shape {
            path: if shape.empty {
                skia_safe::Path::new()
            } else {
                shape.path.clone()
            },
            geometry: shape.geometry,
            clip_rule: fill_rule(*element.props.clip_rule),
            anti_alias: shape_rendering(*element.props.shape_rendering).anti_alias(),
        })
    }

    /// The `marker` element a shape has at a kind of vertex, unless it is
    /// being painted already.
    pub(super) fn marker(&self, element: &Element<'a>, kind: MarkerKind) -> Option<Element<'a>> {
        let node = self.referenced(
            match kind {
                MarkerKind::Start => element.props.marker_start,
                MarkerKind::Mid => element.props.marker_mid,
                MarkerKind::End => element.props.marker_end,
            },
            "marker",
        )?;
        self.may_nest(node).then(|| self.resource(node))
    }

    pub(super) fn marker_attributes(&self, node: NodeId) -> MarkerAttributes {
        let length = |name| self.source.length(node, name);
        let view_box = self.source.attribute(node, "viewBox");
        MarkerAttributes {
            marker_width: length("markerWidth"),
            marker_height: length("markerHeight"),
            ref_x: length("refX"),
            ref_y: length("refY"),
            units: match self.source.attribute(node, "markerUnits") {
                Some("userSpaceOnUse") => MarkerUnits::UserSpaceOnUse,
                _ => MarkerUnits::StrokeWidth,
            },
            orient: self
                .source
                .attribute(node, "orient")
                .and_then(Orient::parse)
                .unwrap_or_default(),
            view_box: view_box.and_then(parse_view_box),
            empty_view_box: view_box.is_some_and(is_empty_view_box),
            preserve_aspect_ratio: self.source.preserve_aspect_ratio(node).unwrap_or_default(),
        }
    }

    /// The segments markers are placed on, for the shapes that take them.
    pub(super) fn marker_segments(&self, node: NodeId, viewport: Viewport) -> Option<Vec<Segment>> {
        let context = self.source.context(node, viewport);
        let points = |closed: bool| {
            let mut segments: Vec<_> =
                parse_points(self.source.attribute(node, "points").unwrap_or(""))
                    .into_iter()
                    .enumerate()
                    .map(|(index, point)| match index {
                        0 => Segment::MoveTo(point),
                        _ => Segment::LineTo(point),
                    })
                    .collect();
            if closed && !segments.is_empty() {
                segments.push(Segment::Close);
            }
            segments
        };
        Some(match self.source.name(node) {
            "path" => PathData::parse(self.source.attribute(node, "d").unwrap_or("")).segments,
            "line" => {
                let point = |x, y| self.line_point(node, x, y, &context);
                vec![
                    Segment::MoveTo(point("x1", "y1")),
                    Segment::LineTo(point("x2", "y2")),
                ]
            }
            "polyline" => points(false),
            "polygon" => points(true),
            _ => return None,
        })
    }

    fn line_point(&self, node: NodeId, x: &str, y: &str, context: &LengthContext) -> Point {
        let length = |name, axis| {
            self.source
                .length(node, name)
                .map_or(0.0, |length| length.resolve(axis, context))
        };
        Point::new(length(x, Axis::Horizontal), length(y, Axis::Vertical))
    }

    /// Paint a shape's markers, on a canvas that carries its transform.
    pub(super) fn markers(
        &self,
        canvas: &Canvas,
        element: &Element<'a>,
        style: &SvgPaintStyle,
        ctm: &Matrix,
        space: Space,
    ) {
        if !has_markers(element) {
            return;
        }
        let Some(segments) = self.marker_segments(element.node, space.viewport) else {
            return;
        };
        let saved = self
            .context_paint
            .replace(Some((style.fill.clone(), style.stroke.clone())));
        for position in marker_positions(&segments) {
            if let Some(marker) = self.marker(element, position.kind) {
                self.paint_marker(canvas, element, &marker, &position, ctm, space);
            }
        }
        self.context_paint.replace(saved);
    }

    fn paint_marker(
        &self,
        canvas: &Canvas,
        element: &Element<'a>,
        marker: &Element<'a>,
        position: &MarkerPosition,
        ctm: &Matrix,
        space: Space,
    ) {
        let Some(_reference) = self.limits.follow(1) else {
            return;
        };
        let attributes = self.marker_attributes(marker.node);
        let Some(placement) = attributes.place(
            position,
            self.stroke_width(element, space.viewport),
            &self.source.context(element.node, space.viewport),
        ) else {
            return;
        };
        canvas.save();
        self.enter(canvas, ctm, space);
        canvas.concat(&to_sk_matrix(&placement.transform));
        if self.clips(marker.node) {
            clip_viewport(canvas, placement.viewport, false);
        }
        let steps = [ctm, &placement.transform, &placement.content_transform];
        let content = Space {
            to_host: steps
                .iter()
                .fold(space.to_host, |to_host, step| to_host.then_apply(step)),
            ..space
        };
        let size = Viewport::of(attributes.view_box.unwrap_or(placement.viewport));
        self.active.borrow_mut().push(marker.node);
        let outer = self.marker_transforms.borrow().len();
        self.marker_transforms
            .borrow_mut()
            .extend(steps.map(to_sk_matrix));
        self.children(canvas, marker, &Matrix::IDENTITY, content.inside(size));
        self.marker_transforms.borrow_mut().truncate(outer);
        self.active.borrow_mut().pop();
        canvas.restore();
    }
}
