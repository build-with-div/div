//! What SVG paint reads of an element: its computed style and the
//! attributes that are geometry, as the types `div-svg` paints with.

use div_dom::{AttributeNamespace, Document, Namespace, NodeId};
use div_style::{
    Color, ComputedStyle, Display, Length as StyleLength, LengthValue, SvgDashArray, SvgFillRule,
    SvgLineCap, SvgLineJoin, SvgPaintLayer, SvgPaintOrder, SvgPaintValue, SvgReference,
    SvgShapeRendering, Transform2D, TransformList, TransformOperation, Visibility,
};
use div_svg::geometry::{path_from_data, FillRule, LineCap, LineJoin, StrokeStyle};
use div_svg::length::{Axis, Length, LengthContext, Unit};
use div_svg::paint::{PaintLayer, PaintOrder, ShapeRendering};
use div_svg::shapes::{self, Shape};
use div_svg::transform::{parse_transform_list, Matrix};
use div_svg::viewport::{
    is_empty_view_box, parse_view_box, PreserveAspectRatio, ViewportAttributes,
};
use div_svg::{PathData, Rect};
use skia_safe::Color4f;

macro_rules! inherited {
    ($($index:literal $name:ident: $ty:ty = $field:ident $(($deref:tt))?;)+) => {
        /// The inherited properties of one element, in the order of
        /// `div_style::SVG_INHERITED_PROPERTIES`.
        #[derive(Clone, Copy)]
        pub(super) struct Props<'a> { $(pub $name: &'a $ty,)+ }

        impl<'a> Props<'a> {
            /// The element's own computed values.
            pub fn own(style: &'a ComputedStyle) -> Self {
                Self { $($name: &style.$field,)+ }
            }

            /// The values of an element that inherits from `self` rather
            /// than from its DOM parent: its own where it declares one.
            pub fn cascade(self, style: &'a ComputedStyle, declared: u32) -> Self {
                Self {
                    $($name: if declared & (1 << $index) != 0 { &style.$field } else { self.$name },)+
                }
            }
        }
    };
}

inherited! {
    0 color: Color = color;
    1 fill: SvgPaintValue = fill;
    2 stroke: SvgPaintValue = stroke;
    3 fill_opacity: f32 = fill_opacity;
    4 stroke_opacity: f32 = stroke_opacity;
    5 fill_rule: SvgFillRule = fill_rule;
    6 clip_rule: SvgFillRule = clip_rule;
    7 stroke_width: StyleLength = stroke_width;
    8 stroke_linecap: SvgLineCap = stroke_linecap;
    9 stroke_linejoin: SvgLineJoin = stroke_linejoin;
    10 stroke_miterlimit: f32 = stroke_miterlimit;
    11 stroke_dasharray: SvgDashArray = stroke_dasharray;
    12 stroke_dashoffset: StyleLength = stroke_dashoffset;
    13 paint_order: SvgPaintOrder = paint_order;
    14 shape_rendering: SvgShapeRendering = shape_rendering;
    15 marker_start: SvgReference = marker_start;
    16 marker_mid: SvgReference = marker_mid;
    17 marker_end: SvgReference = marker_end;
    18 visibility: Visibility = visibility;
}

/// What an element's lengths and children are laid out in: the size of the
/// nearest viewport, in user units.
#[derive(Clone, Copy, Debug)]
pub(super) struct Viewport {
    pub width: f32,
    pub height: f32,
}

impl Viewport {
    pub fn of(rect: Rect) -> Self {
        Self {
            width: rect.width,
            height: rect.height,
        }
    }
}

pub(super) fn color4f(color: Color) -> Color4f {
    Color4f::new(color.r, color.g, color.b, color.a)
}

pub(super) fn fill_rule(rule: SvgFillRule) -> FillRule {
    match rule {
        SvgFillRule::NonZero => FillRule::NonZero,
        SvgFillRule::EvenOdd => FillRule::EvenOdd,
    }
}

pub(super) fn shape_rendering(value: SvgShapeRendering) -> ShapeRendering {
    match value {
        SvgShapeRendering::Auto => ShapeRendering::Auto,
        SvgShapeRendering::OptimizeSpeed => ShapeRendering::OptimizeSpeed,
        SvgShapeRendering::CrispEdges => ShapeRendering::CrispEdges,
        SvgShapeRendering::GeometricPrecision => ShapeRendering::GeometricPrecision,
    }
}

pub(super) fn paint_order(order: SvgPaintOrder) -> PaintOrder {
    let layer = |layer| match layer {
        SvgPaintLayer::Fill => PaintLayer::Fill,
        SvgPaintLayer::Stroke => PaintLayer::Stroke,
        SvgPaintLayer::Markers => PaintLayer::Markers,
    };
    PaintOrder([layer(order.0), layer(order.1), layer(order.2)])
}

/// A computed length as `div-svg` resolves it; `None` for `auto`.
pub(super) fn svg_length(
    length: &StyleLength,
    axis: Axis,
    context: &LengthContext,
) -> Option<Length> {
    if length.is_fixed() {
        return Some(Length {
            value: length.value(),
            unit: Unit::Px,
        });
    }
    let percent = Length {
        value: length.value(),
        unit: Unit::Percent,
    };
    if length.is_percent() {
        return Some(percent);
    }
    length.is_calculated().then(|| Length {
        value: percent.resolve(axis, context) + length.calc_offset(),
        unit: Unit::Px,
    })
}

/// A computed length in user units, `0` for `auto`.
pub(super) fn resolve(length: &StyleLength, axis: Axis, context: &LengthContext) -> f32 {
    svg_length(length, axis, context).map_or(0.0, |length| length.resolve(axis, context))
}

/// The namespaces `foreignObject` content may be in, which are the only
/// extensions Chromium supports.
const EXTENSIONS: [&str; 2] = [
    "http://www.w3.org/1999/xhtml",
    "http://www.w3.org/1998/Math/MathML",
];

/// `requiredExtensions`: whether every extension it lists is supported. An
/// empty list is not.
fn extensions_supported(list: &str) -> bool {
    let mut extensions = list.split_ascii_whitespace().peekable();
    extensions.peek().is_some() && extensions.all(|extension| EXTENSIONS.contains(&extension))
}

/// The user's language. Div does not read the system's yet; this is the
/// default of the pinned Chromium.
const USER_LANGUAGE: &str = "en-US";

/// `systemLanguage`: whether one of the languages it lists is the user's.
/// Chromium compares the primary subtags alone, takes spaces for commas, and
/// finds nothing in a list that starts with either.
fn language_matches(list: &str, user: &str) -> bool {
    let separator = |c: char| c == ',' || c.is_ascii_whitespace();
    let primary = |tag: &str| {
        let end = tag.find('-').unwrap_or(tag.len());
        tag[..end].to_ascii_lowercase()
    };
    !list.starts_with(separator)
        && list
            .split(separator)
            .any(|tag| !tag.is_empty() && primary(tag) == primary(user))
}

/// The value of the `transform` property a `transform` attribute with this
/// matrix declares.
pub fn presentation_transform(matrix: &Matrix) -> TransformList {
    TransformList(vec![TransformOperation::Matrix(Transform2D {
        a: matrix.a as f32,
        b: matrix.b as f32,
        c: matrix.c as f32,
        d: matrix.d as f32,
        e: matrix.e as f32,
        f: matrix.f as f32,
    })])
}

/// Read access to the document's SVG elements.
#[derive(Clone, Copy)]
pub(super) struct Source<'a> {
    pub doc: &'a Document,
}

impl<'a> Source<'a> {
    pub fn style(self, node: NodeId) -> &'a ComputedStyle {
        self.doc.node(node).computed_style()
    }

    pub fn declared(self, node: NodeId) -> u32 {
        self.doc.node(node).svg_declared
    }

    pub fn attribute(self, node: NodeId, name: &str) -> Option<&'a str> {
        self.doc.node(node).plain_attribute(name)
    }

    /// The local name of an SVG element, or `""` for anything else.
    pub fn name(self, node: NodeId) -> &'a str {
        let data = self.doc.node(node);
        if data.namespace == Namespace::Svg {
            data.local_name().unwrap_or("")
        } else {
            ""
        }
    }

    /// Whether an element is rendered where it is: it has a box, and its
    /// conditional attributes hold.
    pub fn rendered(self, node: NodeId) -> bool {
        self.style(node).display != Display::None && self.conditions_hold(node)
    }

    /// The conditional processing attributes (SVG 2, section 5.9).
    pub fn conditions_hold(self, node: NodeId) -> bool {
        self.attribute(node, "requiredExtensions")
            .is_none_or(extensions_supported)
            && self
                .attribute(node, "systemLanguage")
                .is_none_or(|languages| language_matches(languages, USER_LANGUAGE))
    }

    pub fn children(self, node: NodeId) -> impl Iterator<Item = NodeId> + 'a {
        self.doc
            .children(node)
            .filter(move |child| !self.name(*child).is_empty())
    }

    pub fn context(self, node: NodeId, viewport: Viewport) -> LengthContext {
        let font_size = self.style(node).font_size;
        LengthContext {
            viewport_width: viewport.width,
            viewport_height: viewport.height,
            font_size,
            root_font_size: self.style(self.doc.root()).font_size,
            x_height: font_size * 0.5,
        }
    }

    pub fn length(self, node: NodeId, name: &str) -> Option<Length> {
        self.attribute(node, name).and_then(Length::parse)
    }

    /// The value of `href`, or else of `xlink:href`.
    pub fn link(self, node: NodeId) -> Option<&'a str> {
        let data = self.doc.node(node);
        data.plain_attribute("href").or_else(|| {
            data.attributes
                .get_ns(AttributeNamespace::XLink, "href")
                .map(String::as_str)
        })
    }

    /// What it names in this document.
    pub fn href(self, node: NodeId) -> Option<&'a str> {
        self.link(node)?.trim().strip_prefix('#')
    }

    /// The first element of the document with this `id`.
    pub fn by_id(self, id: &str) -> Option<NodeId> {
        if id.is_empty() {
            return None;
        }
        let mut pending = vec![self.doc.root()];
        while let Some(node) = pending.pop() {
            let data = self.doc.node(node);
            if data.plain_attribute("id") == Some(id) {
                return Some(node);
            }
            let start = pending.len();
            pending.extend(self.doc.children(node));
            pending[start..].reverse();
        }
        None
    }

    /// The SVG element of this name a reference is to.
    pub fn reference(self, reference: &SvgReference, name: &str) -> Option<NodeId> {
        self.by_id(reference.fragment()?)
            .filter(|node| self.name(*node) == name)
    }

    /// Whether `node` is `ancestor` or inside it.
    pub fn contains(self, ancestor: NodeId, node: NodeId) -> bool {
        let mut current = node;
        while !current.is_none() {
            if current == ancestor {
                return true;
            }
            current = self.doc.node(current).parent;
        }
        false
    }

    pub fn is_shape(self, node: NodeId) -> bool {
        matches!(
            self.name(node),
            "rect" | "circle" | "ellipse" | "line" | "polyline" | "polygon" | "path"
        )
    }

    /// The transform from the element's user space to its parent's, without
    /// a `use`'s translation: the computed `transform`, which the attribute
    /// of that name sets below every rule.
    pub fn transform(self, node: NodeId, viewport: Viewport) -> Matrix {
        let style = self.style(node);
        let Some(list) = style
            .native_transform
            .as_ref()
            .filter(|list| !list.0.is_empty())
        else {
            return Matrix::IDENTITY;
        };
        // The computed value holds the attribute's matrix in single
        // precision. Where the attribute won the cascade, its own matrix is
        // the exact one.
        let matrix = self
            .attribute(node, "transform")
            .and_then(parse_transform_list)
            .filter(|matrix| *list == presentation_transform(matrix))
            .unwrap_or_else(|| {
                // `transform-box` is initially the view box.
                let size = (f64::from(viewport.width), f64::from(viewport.height));
                let matrix = div_style::transform_list_matrix(list, size).0;
                Matrix::new(
                    matrix[0], matrix[1], matrix[4], matrix[5], matrix[12], matrix[13],
                )
            });
        // Chromium's own style sheet puts the origin of every `svg` inside
        // another at zero; that of an outer one is the middle of its box.
        let origin = if self.name(node) == "svg"
            && self.declared(node) & div_style::SVG_TRANSFORM_ORIGIN_DECLARED == 0
        {
            (0.0, 0.0)
        } else {
            let context = self.context(node, viewport);
            (
                f64::from(resolve(
                    &style.transform_origin.0,
                    Axis::Horizontal,
                    &context,
                )),
                f64::from(resolve(&style.transform_origin.1, Axis::Vertical, &context)),
            )
        };
        if origin == (0.0, 0.0) {
            return matrix;
        }
        Matrix::translate(origin.0, origin.1)
            .then_apply(&matrix)
            .then_apply(&Matrix::translate(-origin.0, -origin.1))
    }

    /// A basic shape or path, in its own user space.
    pub fn shape(self, node: NodeId, viewport: Viewport) -> Shape {
        let context = self.context(node, viewport);
        let style = self.style(node);
        let css = |length: &StyleLength, axis| resolve(length, axis, &context);
        let radius = |length: &StyleLength, axis| {
            svg_length(length, axis, &context).map(|length| length.resolve(axis, &context))
        };
        let attribute = |name: &str, axis| {
            self.length(node, name)
                .map_or(0.0, |length| length.resolve(axis, &context))
        };
        let mut shape = match self.name(node) {
            "path" => Shape::from_path(path_from_data(&PathData::parse(
                self.attribute(node, "d").unwrap_or(""),
            ))),
            "rect" => shapes::rect(
                css(&style.svg_x, Axis::Horizontal),
                css(&style.svg_y, Axis::Vertical),
                css(&style.width, Axis::Horizontal),
                css(&style.height, Axis::Vertical),
                radius(&style.svg_rx, Axis::Horizontal),
                radius(&style.svg_ry, Axis::Vertical),
            ),
            "circle" => shapes::circle(
                css(&style.svg_cx, Axis::Horizontal),
                css(&style.svg_cy, Axis::Vertical),
                css(&style.svg_r, Axis::Other),
            ),
            "ellipse" => {
                // An `auto` radius takes the other one.
                let rx = radius(&style.svg_rx, Axis::Horizontal);
                let ry = radius(&style.svg_ry, Axis::Vertical);
                shapes::ellipse(
                    css(&style.svg_cx, Axis::Horizontal),
                    css(&style.svg_cy, Axis::Vertical),
                    rx.or(ry).unwrap_or(0.0),
                    ry.or(rx).unwrap_or(0.0),
                )
            }
            "line" => shapes::line(
                attribute("x1", Axis::Horizontal),
                attribute("y1", Axis::Vertical),
                attribute("x2", Axis::Horizontal),
                attribute("y2", Axis::Vertical),
            ),
            name => shapes::poly(
                self.attribute(node, "points").unwrap_or(""),
                name == "polygon",
            ),
        };
        shape.path_length = self
            .attribute(node, "pathLength")
            .and_then(|text| text.trim().parse().ok());
        shape
    }

    pub fn viewport_attributes(self, node: NodeId, viewport: Viewport) -> ViewportAttributes {
        let context = self.context(node, viewport);
        let style = self.style(node);
        let view_box = self.attribute(node, "viewBox");
        let symbol = self.name(node) == "symbol";
        let css = |name: &str, length: &StyleLength, axis| {
            if symbol {
                self.length(node, name)
            } else {
                svg_length(length, axis, &context)
            }
        };
        ViewportAttributes {
            x: css("x", &style.svg_x, Axis::Horizontal),
            y: css("y", &style.svg_y, Axis::Vertical),
            width: css("width", &style.width, Axis::Horizontal),
            height: css("height", &style.height, Axis::Vertical),
            view_box: view_box.and_then(parse_view_box),
            empty_view_box: view_box.is_some_and(is_empty_view_box),
            preserve_aspect_ratio: self.preserve_aspect_ratio(node).unwrap_or_default(),
        }
    }

    pub fn preserve_aspect_ratio(self, node: NodeId) -> Option<PreserveAspectRatio> {
        self.attribute(node, "preserveAspectRatio")
            .and_then(PreserveAspectRatio::parse)
    }
}

/// The stroke of a shape, with lengths resolved against the viewport.
pub(super) fn stroke_style(props: &Props, context: &LengthContext) -> StrokeStyle {
    StrokeStyle {
        width: resolve(props.stroke_width, Axis::Other, context),
        cap: match props.stroke_linecap {
            SvgLineCap::Butt => LineCap::Butt,
            SvgLineCap::Round => LineCap::Round,
            SvgLineCap::Square => LineCap::Square,
        },
        join: match props.stroke_linejoin {
            SvgLineJoin::Miter => LineJoin::Miter,
            SvgLineJoin::Round => LineJoin::Round,
            SvgLineJoin::Bevel => LineJoin::Bevel,
        },
        miter_limit: *props.stroke_miterlimit,
        dash_array: props
            .stroke_dasharray
            .0
            .iter()
            .map(|dash| match dash {
                LengthValue::Computed(length) => resolve(length, Axis::Other, context),
                // Computed styles hold no other unit.
                _ => 0.0,
            })
            .collect(),
        dash_offset: resolve(props.stroke_dashoffset, Axis::Other, context),
    }
}
