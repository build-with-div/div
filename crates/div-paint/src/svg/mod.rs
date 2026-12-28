//! Inline SVG: paints what is in an outer `svg` from the document.
//!
//! `div-svg` draws one shape, clip, mask, marker or paint server. This module
//! walks the elements, reads their computed styles and attributes
//! (`style.rs`), resolves their references (`references.rs`) and composes
//! transforms and effects. Coordinates below the outer `svg` are user units;
//! its own transform carries the document's zoom.
//!
//! Not applied to elements inside an `svg` yet: `mix-blend-mode`,
//! `isolation`, `backdrop-filter` and the shapes of `clip-path`.

mod attributes;
mod bounds;
mod boxes;
mod canvas;
mod embedded;
mod hit;
mod image;
mod limits;
mod outer_clip;
mod references;
mod sheet;
mod style;
mod text;
mod xml;

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use div_dom::{Document, NodeId};
use div_geometry::{LayoutUnit, PhysicalOffset};
use div_layout::Fragment;
use div_style::{Overflow, SvgPaintValue, SvgVectorEffect, Visibility};
use div_svg::clip::clip_content;
use div_svg::mask::mask_content;
use div_svg::paint::{
    clip_viewport, paint_shape, root_transform, to_sk_matrix, RootBox, SvgPaint, SvgPaintStyle,
};
use div_svg::transform::Matrix;
use div_svg::viewport::{view_box_transform, NestedViewport};
use div_svg::Rect;
use skia_safe::canvas::SaveLayerFlags;
use skia_safe::{Color4f, Paint, Rect as SkRect, M44};

pub use attributes::{svg_declared_properties, svg_presentation_declarations};
pub use boxes::BoxClipRegion;
pub(crate) use boxes::{is_html_in_svg, BoxClip, BoxMask};
pub use embedded::{set_svg_html, svg_html_transform, svg_html_viewport, SvgHtml};
pub use hit::{svg_element_at, svg_element_rect, svg_html_is_open_at};
pub(crate) use image::SvgImage;
use limits::{Ids, Limits, TRANSFORMS_PER_WORK};
use outer_clip::OuterClip;
pub use style::presentation_transform;
use style::{
    color4f, fill_rule, paint_order, shape_rendering, stroke_style, Props, Source, Viewport,
};
pub(crate) use xml::is_svg as is_svg_file;

type Canvas = dyn crate::paint_record::PaintCanvas;

/// One element as it is painted: in place, or in an instance a `use` makes.
#[derive(Clone, Copy)]
struct Element<'a> {
    node: NodeId,
    props: Props<'a>,
    /// Its properties inherit from the `use` it is shown through.
    instance: bool,
}

/// The coordinate systems paint works in.
#[derive(Clone, Copy)]
struct Space {
    /// The canvas's transform where the content starts: the outer `svg`'s
    /// snapped border box. It stays an operation of its own, because a large
    /// offset would take precision from the transforms after it.
    base: skia_safe::Matrix,
    /// From the outer `svg`'s user space to the space strokes with
    /// `vector-effect: non-scaling-stroke` keep their width in.
    to_host: Matrix,
    viewport: Viewport,
}

impl Space {
    fn inside(self, viewport: Viewport) -> Self {
        Self { viewport, ..self }
    }
}

struct Painter<'a> {
    source: Source<'a>,
    ids: RefCell<Ids<'a>>,
    limits: Rc<Limits>,
    /// The `use` elements whose instances are being visited, outermost first.
    uses: RefCell<Vec<NodeId>>,
    /// The markers, masks and patterns being painted: one that refers to
    /// itself is not painted again.
    active: RefCell<Vec<NodeId>>,
    /// The fill and stroke that `context-fill` and `context-stroke` take in
    /// the marker being painted.
    context_paint: RefCell<Option<(SvgPaint, SvgPaint)>>,
    /// The transforms from a space's base to the marker being painted, which
    /// the canvas composes one by one.
    marker_transforms: RefCell<Vec<skia_safe::Matrix>>,
    /// The alpha of a group opacity folded into the one draw under it.
    folded_alpha: Cell<Option<f32>>,
    /// Device pixels per user unit where the element being painted is.
    place_scale: Cell<(f32, f32)>,
    /// Device pixels per unit of the recording being made, for a pattern or
    /// a mask.
    recording_scale: Cell<(f32, f32)>,
    /// The `foreignObject` a hit test asks for: it takes every point, so what
    /// is found is what lies above it.
    open_html: Cell<Option<NodeId>>,
}

/// The outer `svg`'s box in layout pixels, and the transform from its user
/// space to its snapped border box.
struct Root {
    origin: (i32, i32),
    clip: OuterClip,
    transform: Matrix,
    to_host: Matrix,
    viewport: Viewport,
}

/// Where layout put an outer `svg`. `None` when its box is empty and it
/// paints nothing.
fn root(source: Source, fragment: &Fragment, offset: PhysicalOffset) -> Option<Root> {
    let snap = |start: LayoutUnit, size: LayoutUnit| {
        let origin = start.round_i32();
        (origin, (start + size).round_i32() - origin)
    };
    let content_offset = fragment.content_offset();
    let content = fragment.content_size();
    let (left, width) = snap(offset.left, fragment.size.width);
    let (top, height) = snap(offset.top, fragment.size.height);
    let (_, content_width) = snap(offset.left + content_offset.left, content.width);
    let (_, content_height) = snap(offset.top + content_offset.top, content.height);
    let border_box = RootBox {
        snapped: (0, 0, width, height),
        size: (fragment.size.width.to_f32(), fragment.size.height.to_f32()),
        is_document_element: false,
    };
    if !border_box.renders() || content_width <= 0 || content_height <= 0 {
        return None;
    }
    let zoom = source.doc.zoom();
    let node = fragment.node_id;
    let (width, height) = (content.width.to_f32(), content.height.to_f32());
    let attributes = source.viewport_attributes(node, Viewport { width, height });
    let (fit, viewport) = match attributes.view_box {
        Some(view_box) => (
            view_box_transform(view_box, attributes.preserve_aspect_ratio, width, height),
            Viewport::of(view_box),
        ),
        None => (
            Matrix::scale(zoom, zoom),
            Viewport {
                width: (content.width.to_f64() / zoom) as f32,
                height: (content.height.to_f64() / zoom) as f32,
            },
        ),
    };
    let local = Matrix::translate(content_offset.left.to_f64(), content_offset.top.to_f64())
        .then_apply(&fit);
    Some(Root {
        origin: (left, top),
        clip: OuterClip::of(source.doc, &source.doc.node(node).style, fragment, offset),
        transform: root_transform(&border_box, &local),
        to_host: Matrix::scale(zoom, zoom).inverse()?,
        viewport,
    })
}

/// Paint the content of an outer `svg`, whose box is `fragment` at `offset`.
/// `opacity` is the part of the box's own group opacity its caller has left
/// to its content.
pub(crate) fn paint_inline_svg(
    canvas: &Canvas,
    doc: &Document,
    fragment: &Fragment,
    offset: PhysicalOffset,
    opacity: f32,
) {
    let source = Source { doc };
    let node = fragment.node_id;
    if !source.conditions_hold(node) {
        return;
    }
    let Some(root) = root(source, fragment, offset) else {
        return;
    };
    canvas.legacy_helper_boundary();
    let painter = Painter::new(source);
    let space = Space {
        base: skia_safe::Matrix::concat(
            &canvas.local_to_device_as_3x3(),
            &skia_safe::Matrix::translate(root.origin),
        ),
        to_host: root.to_host,
        viewport: root.viewport,
    };
    let style = source.style(node);
    canvas.save();
    root.clip.apply(canvas);
    if opacity < 1.0 {
        canvas.save_layer_alpha_f(None, opacity);
    }
    let element = Element {
        node,
        props: Props::own(style),
        instance: false,
    };
    painter.children(canvas, &element, &root.transform, space);
    if opacity < 1.0 {
        canvas.restore();
    }
    canvas.restore();
}

/// What an element does in the walk.
enum Kind {
    /// `g`, `a` and `switch`: paints its children.
    Group,
    Use,
    /// An `svg` inside another one.
    Viewport,
    Shape,
    Text,
    Image,
    /// A `foreignObject`.
    Html,
    /// Not painted where it is: resources and descriptions.
    Nothing,
}

impl<'a> Painter<'a> {
    fn new(source: Source<'a>) -> Self {
        Self {
            source,
            ids: RefCell::new(Ids::new(source.doc)),
            limits: Limits::current(),
            uses: RefCell::default(),
            active: RefCell::default(),
            context_paint: RefCell::default(),
            marker_transforms: RefCell::default(),
            folded_alpha: Cell::new(None),
            place_scale: Cell::new((1.0, 1.0)),
            recording_scale: Cell::new((1.0, 1.0)),
            open_html: Cell::new(None),
        }
    }

    /// Put the canvas in the user space `ctm` maps to `space`.
    fn enter(&self, canvas: &Canvas, ctm: &Matrix, space: Space) {
        canvas.set_matrix(&M44::from(space.base));
        let markers = self.marker_transforms.borrow();
        self.limits.spend(markers.len() / TRANSFORMS_PER_WORK);
        for transform in markers.iter() {
            canvas.concat(transform);
        }
        canvas.concat(&to_sk_matrix(ctm));
    }

    fn kind(&self, node: NodeId) -> Kind {
        match self.source.name(node) {
            "svg" if self.source.shows_only_children(node) => Kind::Group,
            "g" | "a" | "switch" => Kind::Group,
            "use" => Kind::Use,
            "text" => Kind::Text,
            "image" => Kind::Image,
            "foreignObject" => Kind::Html,
            "svg" => Kind::Viewport,
            _ if self.source.is_shape(node) => Kind::Shape,
            _ => Kind::Nothing,
        }
    }

    /// `node` as an element inheriting from `parent`.
    fn child(&self, parent: &Element<'a>, node: NodeId, instance: bool) -> Element<'a> {
        let style = self.source.style(node);
        Element {
            node,
            props: if instance {
                parent.props.cascade(style, self.source.declared(node))
            } else {
                Props::own(style)
            },
            instance,
        }
    }

    /// The children of a container that may be painted.
    fn rendered_children(&self, element: &Element<'a>) -> Vec<Element<'a>> {
        let children = self.source.children(element.node);
        // A `switch` shows the first child whose conditions hold (SVG 2,
        // section 5.9.2), and nothing when that one is not displayed.
        let shown: Vec<_> = if self.source.name(element.node) == "switch" {
            children
                .filter(|child| self.source.conditions_hold(*child))
                .take(1)
                .collect()
        } else {
            children.collect()
        };
        self.limits.spend(1 + shown.len());
        shown
            .into_iter()
            .filter(|child| self.source.rendered(*child))
            .map(|child| self.child(element, child, element.instance))
            .collect()
    }

    /// Visit what a `use` shows, with the elements it is inside of recorded
    /// so that a reference back to one of them shows nothing.
    fn with_instance<R>(
        &self,
        element: &Element<'a>,
        visit: impl FnOnce(&Element<'a>) -> R,
    ) -> Option<R> {
        let target = self.by_id(self.source.href(element.node)?)?;
        if self.source.name(target).is_empty() || !self.source.rendered(target) {
            return None;
        }
        // The cycle test looks at every `use` around this one.
        let _reference = self.limits.follow(1 + self.uses.borrow().len())?;
        self.uses.borrow_mut().push(element.node);
        let cycle = self
            .uses
            .borrow()
            .iter()
            .any(|used| self.source.contains(target, *used));
        let result = (!cycle).then(|| visit(&self.child(element, target, true)));
        self.uses.borrow_mut().pop();
        result
    }

    fn nested_viewport(&self, node: NodeId, viewport: Viewport) -> Option<NestedViewport> {
        self.source
            .viewport_attributes(node, viewport)
            .resolve(&self.source.context(node, viewport))
    }

    /// The viewport of a `symbol` or `svg` shown through `element`, a `use`.
    fn instance_viewport(
        &self,
        element: NodeId,
        target: NodeId,
        viewport: Viewport,
    ) -> Option<NestedViewport> {
        self.use_attributes(element, viewport).instance_viewport(
            &self.source.viewport_attributes(target, viewport),
            &self.source.context(element, viewport),
        )
    }

    /// The transform from an element's user space to its parent's.
    fn local_transform(&self, node: NodeId, viewport: Viewport) -> Matrix {
        if self.source.shows_only_children(node) {
            return Matrix::IDENTITY;
        }
        let transform = self.source.transform(node, viewport);
        if self.source.name(node) != "use" {
            return transform;
        }
        let context = self.source.context(node, viewport);
        transform.then_apply(&self.use_attributes(node, viewport).translation(&context))
    }

    fn children(&self, canvas: &Canvas, parent: &Element<'a>, ctm: &Matrix, space: Space) {
        for child in self.rendered_children(parent) {
            self.element(canvas, &child, ctm, space);
        }
    }

    /// Paint one element. `ctm` is its parent's user space.
    fn element(&self, canvas: &Canvas, element: &Element<'a>, ctm: &Matrix, space: Space) {
        let Some(_visit) = self.limits.visit() else {
            return;
        };
        let node = element.node;
        match self.kind(node) {
            Kind::Nothing => {}
            Kind::Group => {
                let ctm = ctm.then_apply(&self.local_transform(node, space.viewport));
                self.with_effects(canvas, element, &ctm, space, |canvas| {
                    self.children(canvas, element, &ctm, space)
                });
            }
            Kind::Use => {
                let ctm = ctm.then_apply(&self.local_transform(node, space.viewport));
                self.with_effects(canvas, element, &ctm, space, |canvas| {
                    self.with_instance(element, |target| {
                        if !matches!(self.source.name(target.node), "svg" | "symbol") {
                            self.element(canvas, target, &ctm, space);
                        } else if let Some(viewport) =
                            self.instance_viewport(node, target.node, space.viewport)
                        {
                            self.viewport(canvas, target, &ctm, &viewport, space);
                        }
                    });
                });
            }
            Kind::Viewport => {
                let ctm = ctm.then_apply(&self.source.transform(node, space.viewport));
                if let Some(viewport) = self.nested_viewport(node, space.viewport) {
                    self.with_effects(canvas, element, &ctm, space, |canvas| {
                        self.viewport(canvas, element, &ctm, &viewport, space)
                    });
                }
            }
            Kind::Text => {
                let ctm = ctm.then_apply(&self.source.transform(node, space.viewport));
                self.with_effects(canvas, element, &ctm, space, |canvas| {
                    self.text(canvas, element, &ctm, space)
                });
            }
            Kind::Image => {
                let ctm = ctm.then_apply(&self.source.transform(node, space.viewport));
                self.with_effects(canvas, element, &ctm, space, |canvas| {
                    self.image(canvas, element, &ctm, space)
                });
            }
            Kind::Html => {
                let ctm = ctm.then_apply(&self.source.transform(node, space.viewport));
                self.with_effects(canvas, element, &ctm, space, |canvas| {
                    self.html(canvas, element, &ctm, space)
                });
            }
            Kind::Shape => {
                if *element.props.visibility != Visibility::Visible {
                    return;
                }
                let ctm = ctm.then_apply(&self.source.transform(node, space.viewport));
                self.with_effects(canvas, element, &ctm, space, |canvas| {
                    self.shape(canvas, element, &ctm, space)
                });
            }
        }
    }

    /// The children of an element that establishes a viewport, clipped to it
    /// unless its overflow is visible.
    fn viewport(
        &self,
        canvas: &Canvas,
        element: &Element<'a>,
        ctm: &Matrix,
        viewport: &NestedViewport,
        space: Space,
    ) {
        canvas.save();
        self.enter(canvas, ctm, space);
        if self.clips(element.node) {
            clip_viewport(canvas, viewport.viewport, true);
        }
        let inner = ctm.then_apply(&viewport.content_transform());
        let (width, height) = viewport.content_size();
        self.children(
            canvas,
            element,
            &inner,
            space.inside(Viewport { width, height }),
        );
        canvas.restore();
    }

    /// Whether an element that establishes a viewport clips to it. `auto`
    /// does not: an SVG viewport has no scrollbars.
    fn clips(&self, node: NodeId) -> bool {
        let style = self.source.style(node);
        !matches!(style.overflow_x, Overflow::Visible | Overflow::Auto)
    }

    fn shape(&self, canvas: &Canvas, element: &Element<'a>, ctm: &Matrix, space: Space) {
        // The alpha is for the one shape under it that draws.
        let folded = match self.folded_alpha.get() {
            Some(alpha) if self.draws(element, space.viewport) > 0 => {
                self.folded_alpha.set(None);
                alpha
            }
            _ => 1.0,
        };
        let node = element.node;
        let mut style = self.paint_style(element, space);
        style.fill_opacity *= folded;
        style.stroke_opacity *= folded;
        canvas.save();
        self.enter(canvas, ctm, space);
        paint_shape(
            canvas,
            &self.geometry(node, space.viewport),
            &style,
            Some(&space.to_host.then_apply(ctm)),
            &mut |canvas| self.markers(canvas, element, &style, ctm, space),
        );
        canvas.restore();
    }

    fn paint_style(&self, element: &Element<'a>, space: Space) -> SvgPaintStyle {
        let props = &element.props;
        let context = self.source.context(element.node, space.viewport);
        SvgPaintStyle {
            fill: self.paint(props.fill, element, space),
            fill_opacity: props.fill_opacity.clamp(0.0, 1.0),
            fill_rule: fill_rule(*props.fill_rule),
            stroke: self.paint(props.stroke, element, space),
            stroke_opacity: props.stroke_opacity.clamp(0.0, 1.0),
            stroke_style: stroke_style(props, &context),
            paint_order: paint_order(*props.paint_order),
            shape_rendering: shape_rendering(*props.shape_rendering),
            non_scaling_stroke: self.source.style(element.node).vector_effect
                == SvgVectorEffect::NonScalingStroke,
        }
    }

    /// `fill` or `stroke`, resolved. A reference to nothing usable is its
    /// fallback, or no paint without one.
    fn paint(&self, value: &SvgPaintValue, element: &Element<'a>, space: Space) -> SvgPaint {
        let color = |value: &SvgPaintValue| -> Option<Color4f> {
            match value {
                SvgPaintValue::Color(color) => Some(color4f(color.resolve(element.props.color))),
                _ => None,
            }
        };
        let context = |stroke: bool| {
            self.context_paint
                .borrow()
                .as_ref()
                .map_or(SvgPaint::None, |(fill, line)| {
                    if stroke { line } else { fill }.clone()
                })
        };
        match value {
            SvgPaintValue::None => SvgPaint::None,
            SvgPaintValue::Color(_) => color(value).map_or(SvgPaint::None, SvgPaint::Color),
            SvgPaintValue::ContextFill => context(false),
            SvgPaintValue::ContextStroke => context(true),
            SvgPaintValue::Server(reference) => {
                let fallback = reference.fallback.as_ref().and_then(color);
                match self.server(&reference.href, element, space) {
                    Some(server) => SvgPaint::Server { server, fallback },
                    None => fallback.map_or(SvgPaint::None, SvgPaint::Color),
                }
            }
        }
    }

    /// Paint an element with its `filter`, `mask`, group opacity and
    /// `clip-path`, in that order from the inside out. `ctm` is its own user
    /// space.
    fn with_effects(
        &self,
        canvas: &Canvas,
        element: &Element<'a>,
        ctm: &Matrix,
        space: Space,
        paint: impl FnOnce(&Canvas),
    ) {
        let node = element.node;
        if self.source.shows_only_children(node) {
            return paint(canvas);
        }
        let style = self.source.style(node);
        let to_canvas = skia_safe::Matrix::concat(&space.base, &to_sk_matrix(ctm));
        self.place_scale.set(embedded::axis_scales(&to_canvas));
        let filter = crate::effects::element_filter(style);
        let mask = self.mask(canvas, &style.mask_image, space);
        let clip = self.clip(&style.clip_path, space);
        let opacity = style.opacity;
        if filter.is_none() && mask.is_none() && clip.is_none() && opacity >= 1.0 {
            return paint(canvas);
        }
        let reference_box = if mask.is_some() || clip.is_some() {
            self.fill_box(element, space.viewport).unwrap_or_default()
        } else {
            Rect::default()
        };
        let foldable = filter.is_none() && mask.is_none();
        if filter.is_some() {
            self.limits.spend_layer();
        }
        // Filter lengths are in the element's user space.
        let paint = |canvas: &Canvas| match filter {
            None => paint(canvas),
            Some(filter) => {
                let _filter_scope = crate::visible_part::FilterScope::new(true);
                let mut layer = Paint::default();
                layer.set_image_filter(filter);
                canvas.save();
                self.enter(canvas, ctm, space);
                canvas.save_layer_owned(None, Some(&layer), SaveLayerFlags::empty());
                paint(canvas);
                canvas.restore();
                canvas.restore();
            }
        };
        let paint = |canvas: &Canvas| match mask {
            None => paint(canvas),
            Some(mask) => {
                canvas.save();
                self.enter(canvas, ctm, space);
                let visual = self
                    .visual_rect(element, space.viewport)
                    .unwrap_or_default();
                mask_content(canvas, &mask, reference_box, visual, paint);
                canvas.restore();
            }
        };
        // The group opacity is a layer inside the clip, bounded by what is
        // drawn in it. A layer that holds a single drawing operation is
        // folded into it: the operation's alpha is multiplied instead.
        let paint = |canvas: &Canvas| {
            if opacity >= 1.0 {
                paint(canvas);
            } else if foldable && self.single_space_draws(element, space.viewport) == Some(1) {
                self.folded_alpha.set(Some(opacity));
                paint(canvas);
                self.folded_alpha.set(None);
            } else {
                self.limits.spend_layer();
                canvas.save();
                self.enter(canvas, ctm, space);
                let bounds = self
                    .drawable_rect(element, space.viewport)
                    .map(|r| SkRect::from_xywh(r.x, r.y, r.width, r.height));
                canvas.save_layer_alpha_f(bounds, opacity);
                paint(canvas);
                canvas.restore();
                canvas.restore();
            }
        };
        match clip {
            None => paint(canvas),
            Some(clip) => {
                canvas.save();
                self.enter(canvas, ctm, space);
                clip_content(canvas, &clip, reference_box, paint);
                canvas.restore();
            }
        }
    }
}
