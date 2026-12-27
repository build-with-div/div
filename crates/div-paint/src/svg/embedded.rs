//! What an `svg` takes in from outside: pictures (`image`) and HTML
//! (`foreignObject`), SVG 2, sections 12.2 and 12.3.
//!
//! A picture is the node's replaced content, which the engine sets as for an
//! `img`. HTML is laid out by the engine, in a box of its own; paint finds
//! that box in what [`set_svg_html`] was given.

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;
use std::sync::Arc;

use div_dom::{Document, ElementTag, NodeId, ReplacedContent, ReplacedResourceKind};
use div_geometry::{LayoutUnit, PhysicalOffset};
use div_layout::Fragment;
use div_style::{ImageRendering, ImageResourceId, PointerEvents, Visibility};
use div_svg::length::Axis;
use div_svg::transform::Matrix;
use div_svg::viewport::{view_box_transform, Align};
use div_svg::{Point, Rect};
use skia_safe::canvas::SrcRectConstraint;
use skia_safe::{ClipOp, FilterMode, MipmapMode, Paint, Rect as SkRect, SamplingOptions};

use super::bounds::map_rect;
use super::hit::Place;
use super::limits::read_picture;
use super::style::{resolve, svg_length, Source, Viewport};
use super::{Canvas, Element, Painter, Space};
use crate::data_url::{data_url_bytes, strip_scheme};
use crate::image_decoding::{decode_for_element, expect_draw_size};

/// The laid out HTML of a document's `foreignObject` elements.
pub type SvgHtml = HashMap<NodeId, Arc<Fragment>>;

thread_local! {
    static HTML: RefCell<Rc<SvgHtml>> = RefCell::default();
}

/// Use this layout of the `foreignObject` elements for the paints that
/// follow on this thread.
pub fn set_svg_html(html: Rc<SvgHtml>) {
    HTML.set(html);
}

/// The size of a broken picture's sign, which is scaled into the box.
const BROKEN_SIGN: (f32, f32) = (14.0, 16.0);

fn sk_rect(rect: Rect) -> SkRect {
    SkRect::from_xywh(rect.x, rect.y, rect.width, rect.height)
}

fn is_empty(rect: Rect) -> bool {
    // Also when a side is not a number.
    !(rect.width > 0.0 && rect.height > 0.0)
}

fn intersection(a: Rect, b: Rect) -> Rect {
    let (x, y) = (a.x.max(b.x), a.y.max(b.y));
    Rect::new(
        x,
        y,
        (a.x + a.width).min(b.x + b.width) - x,
        (a.y + a.height).min(b.y + b.height) - y,
    )
}

/// The size of a picture in user units, as far as it has one: an SVG file may
/// have only a ratio.
fn natural_size(doc: &Document, content: &ReplacedContent) -> (f32, f32) {
    if content.resource == ReplacedResourceKind::BrokenImageIcon {
        return BROKEN_SIGN;
    }
    let css = |size: Option<f32>| size.map(|size| (f64::from(size) / doc.zoom()) as f32);
    let ratio = content
        .intrinsic_ratio
        .filter(|(width, height)| *width > 0.0 && *height > 0.0)
        .map(|(width, height)| width / height);
    let (width, height) = (css(content.intrinsic_width), css(content.intrinsic_height));
    match (width, height, ratio) {
        (Some(width), Some(height), _) => (width, height),
        (Some(width), None, Some(ratio)) => (width, width / ratio),
        (None, Some(height), Some(ratio)) => (height * ratio, height),
        (None, None, Some(ratio)) if ratio > 2.0 => (300.0, 300.0 / ratio),
        (None, None, Some(ratio)) => (150.0 * ratio, 150.0),
        (width, height, None) => (width.unwrap_or(300.0), height.unwrap_or(150.0)),
    }
}

/// The size an SVG file is drawn at before it is stretched into `place`,
/// which is the default object size (CSS Images 3, section 4.3).
fn file_size(doc: &Document, content: &ReplacedContent, place: Rect) -> (f32, f32) {
    if content.intrinsic_width.is_some() || content.intrinsic_height.is_some() {
        return natural_size(doc, content);
    }
    let Some((width, height)) = content
        .intrinsic_ratio
        .filter(|(width, height)| *width > 0.0 && *height > 0.0)
    else {
        return (place.width, place.height);
    };
    let scale = (place.width / width).min(place.height / height);
    (width * scale, height * scale)
}

impl<'a> Source<'a> {
    fn picture(self, node: NodeId) -> Option<&'a ReplacedContent> {
        self.doc.node(node).replaced.as_ref()
    }

    /// The box of an `image`. A size it leaves out is the picture's own, or
    /// follows from the other one.
    pub fn image_box(self, node: NodeId, viewport: Viewport) -> Rect {
        let context = self.context(node, viewport);
        let style = self.style(node);
        let size = |length, axis| {
            svg_length(length, axis, &context).map(|length| length.resolve(axis, &context))
        };
        let natural = self
            .picture(node)
            .map_or((0.0, 0.0), |content| natural_size(self.doc, content));
        let part = |of: f32, by: f32| if by > 0.0 { of / by } else { 0.0 };
        let (width, height) = match (
            size(&style.width, Axis::Horizontal),
            size(&style.height, Axis::Vertical),
        ) {
            (Some(width), Some(height)) => (width, height),
            (Some(width), None) => (width, width * part(natural.1, natural.0)),
            (None, Some(height)) => (height * part(natural.0, natural.1), height),
            (None, None) => natural,
        };
        Rect::new(
            resolve(&style.svg_x, Axis::Horizontal, &context),
            resolve(&style.svg_y, Axis::Vertical, &context),
            width,
            height,
        )
    }

    /// The box of a `foreignObject`.
    pub fn html_box(self, node: NodeId, viewport: Viewport) -> Rect {
        let context = self.context(node, viewport);
        let style = self.style(node);
        Rect::new(
            resolve(&style.svg_x, Axis::Horizontal, &context),
            resolve(&style.svg_y, Axis::Vertical, &context),
            resolve(&style.width, Axis::Horizontal, &context),
            resolve(&style.height, Axis::Vertical, &context),
        )
    }
}

impl<'a> Painter<'a> {
    /// How many drawing operations an `image` records, or `None` when it is
    /// a file with any number of them.
    pub(super) fn image_draws(&self, element: &Element<'a>, viewport: Viewport) -> Option<usize> {
        let Some(content) = self.source.picture(element.node) else {
            return Some(0);
        };
        if *element.props.visibility != Visibility::Visible
            || is_empty(self.source.image_box(element.node, viewport))
        {
            return Some(0);
        }
        matches!(content.resource, ReplacedResourceKind::Image(_)).then_some(1)
    }

    fn takes_pointers(&self, element: &Element<'a>) -> bool {
        *element.props.visibility == Visibility::Visible
            && self.source.style(element.node).pointer_events != PointerEvents::None
    }

    /// Whether a pointer at `point`, in the element's user space, hits its
    /// box.
    pub(super) fn box_contains(&self, element: &Element<'a>, rect: Rect, point: Point) -> bool {
        self.takes_pointers(element) && super::hit::contains(rect, point)
    }

    /// The same for an `image`, whose right and bottom edges belong to it
    /// (`image-svg-file-fit` in `svg-embedded-v1`).
    pub(super) fn image_takes(&self, element: &Element<'a>, rect: Rect, point: Point) -> bool {
        self.takes_pointers(element)
            && (rect.x..=rect.x + rect.width).contains(&point.x)
            && (rect.y..=rect.y + rect.height).contains(&point.y)
    }

    pub(super) fn image(&self, canvas: &Canvas, element: &Element<'a>, ctm: &Matrix, space: Space) {
        let (doc, node) = (self.source.doc, element.node);
        let Some(content) = self.source.picture(node) else {
            return;
        };
        let place = self.source.image_box(node, space.viewport);
        let natural = natural_size(doc, content);
        if *element.props.visibility != Visibility::Visible
            || is_empty(place)
            || is_empty(Rect::new(0.0, 0.0, natural.0, natural.1))
        {
            return;
        }
        let fit = self.source.preserve_aspect_ratio(node);
        // Where the whole picture goes, and the part of it in the box: with
        // `slice` the box shows less than all.
        let whole = map_rect(
            &Matrix::translate(f64::from(place.x), f64::from(place.y)).then_apply(
                &view_box_transform(
                    Rect::new(0.0, 0.0, natural.0, natural.1),
                    fit.unwrap_or_default(),
                    place.width,
                    place.height,
                ),
            ),
            Rect::new(0.0, 0.0, natural.0, natural.1),
        );
        let shown = intersection(whole, place);
        if is_empty(shown) {
            return;
        }
        canvas.save();
        self.enter(canvas, ctm, space);
        let alpha = self.folded_alpha.take().unwrap_or(1.0);
        match content.resource {
            ReplacedResourceKind::Image(id) => {
                self.raster_image(canvas, node, id, whole, shown, alpha);
            }
            ReplacedResourceKind::StaticSvg(id) => {
                // An SVG file fills the box and fits itself into it, as its
                // own `viewBox` and `preserveAspectRatio` say. Only the value
                // `none` on the `image` counts: it stretches the file from
                // its own size (`image-svg-file-fit*` in `svg-embedded-v1`).
                let stretched = fit.is_some_and(|fit| fit.align == Align::None);
                let (width, height) = if stretched {
                    file_size(doc, content, place)
                } else {
                    (place.width, place.height)
                };
                // The file is painted in layout pixels.
                let zoom = doc.zoom() as f32;
                let (width, height) = (width * zoom, height * zoom);
                // The file's own viewport cuts at whole pixels, besides the
                // box with its soft edges.
                canvas.clip_rect(sk_rect(place), ClipOp::Intersect, false);
                self.limits.paint_picture(|| {
                    let _ = crate::image_resource::paint_svg_resource_patch_tracked(
                        canvas,
                        doc,
                        id,
                        width,
                        height,
                        SkRect::from_wh(width, height),
                        sk_rect(place),
                        alpha,
                        None,
                    );
                });
            }
            ReplacedResourceKind::BrokenImageIcon => {
                crate::broken_image_sign::draw(canvas, sk_rect(whole), alpha);
            }
            _ => {}
        }
        canvas.restore();
    }

    fn raster_image(
        &self,
        canvas: &Canvas,
        node: NodeId,
        id: ImageResourceId,
        whole: Rect,
        shown: Rect,
        alpha: f32,
    ) {
        let doc = self.source.doc;
        let (x, y) = axis_scales(&canvas.local_to_device_as_3x3());
        let (outer_x, outer_y) = self.recording_scale.get();
        let device_size = (
            (whole.width * x * outer_x).round() as i32,
            (whole.height * y * outer_y).round() as i32,
        );
        let at_once = self
            .source
            .attribute(node, "decoding")
            .is_some_and(|decoding| decoding.eq_ignore_ascii_case("sync"));
        let Ok(image) = decode_for_element(doc, id, at_once) else {
            expect_draw_size(doc, id, device_size);
            return;
        };
        let pixelated = self.source.style(node).image_rendering == ImageRendering::Pixelated;
        let (image, filter) = if pixelated {
            (image, FilterMode::Nearest)
        } else {
            let mip = crate::image_resource::decode_raster_resource_for_draw(
                doc,
                id,
                device_size.0,
                device_size.1,
            );
            (mip.unwrap_or(image), FilterMode::Linear)
        };
        let (x, y) = (
            image.width() as f32 / whole.width,
            image.height() as f32 / whole.height,
        );
        let source = SkRect::from_xywh(
            (shown.x - whole.x) * x,
            (shown.y - whole.y) * y,
            shown.width * x,
            shown.height * y,
        );
        let mut paint = Paint::default();
        paint.set_anti_alias(true);
        paint.set_alpha_f(alpha);
        canvas.draw_image_rect_with_sampling_options(
            &image,
            Some((&source, SrcRectConstraint::Strict)),
            sk_rect(shown),
            SamplingOptions::new(filter, MipmapMode::None),
            &paint,
        );
    }

    /// Paint a `foreignObject`. One in an instance of a `use` shows nothing
    /// (`html-used` in `svg-embedded-v1`).
    pub(super) fn html(&self, canvas: &Canvas, element: &Element<'a>, ctm: &Matrix, space: Space) {
        let place = self.source.html_box(element.node, space.viewport);
        if element.instance || is_empty(place) {
            return;
        }
        let Some(fragment) = HTML.with_borrow(|html| html.get(&element.node).cloned()) else {
            return;
        };
        let doc = self.source.doc;
        canvas.save();
        self.enter(canvas, &ctm.then_apply(&html_space(doc)), space);
        // Its edges snap to pixels where they are in the `svg`, so the place
        // is an offset and not a translation of the canvas (the cases at
        // 1.25 in `svg-embedded-v1`).
        self.limits.within(|| {
            crate::painter::paint_fragment_tracked(canvas, &fragment, doc, html_offset(doc, place));
        });
        canvas.restore();
    }
}

/// From layout pixels to user space.
fn html_space(doc: &Document) -> Matrix {
    Matrix::scale(1.0 / doc.zoom(), 1.0 / doc.zoom())
}

/// Where a `foreignObject`'s box is, in the layout pixels of its user space.
fn html_offset(doc: &Document, place: Rect) -> PhysicalOffset {
    // The product has the precision of a user unit: 20.4 at 1.25 is 25.5
    // (`html-fraction` in `svg-embedded-v1`).
    let length = |length: f32| LayoutUnit::from_f32(length * doc.zoom() as f32);
    PhysicalOffset::new(length(place.x), length(place.y))
}

/// How many device pixels a unit of each axis is.
pub(super) fn axis_scales(matrix: &skia_safe::Matrix) -> (f32, f32) {
    (
        matrix.scale_x().hypot(matrix.skew_y()),
        matrix.scale_y().hypot(matrix.skew_x()),
    )
}

/// The size of what the lengths of the `foreignObject` `node` are percentages
/// of, in user units. `fragment` is the box of the outer `svg`. `None` when
/// it is not rendered.
pub fn svg_html_viewport(doc: &Document, fragment: &Fragment, node: NodeId) -> Option<(f32, f32)> {
    let place = Place::of(doc, fragment, node)?;
    Some((place.viewport.width, place.viewport.height))
}

/// From the layout pixels of a `foreignObject`'s box to those of the box of
/// the outer `svg`, as the six numbers of a matrix.
pub fn svg_html_transform(doc: &Document, fragment: &Fragment, node: NodeId) -> Option<[f64; 6]> {
    let place = Place::of(doc, fragment, node)?;
    let html = Source { doc }.html_box(node, place.viewport);
    let offset = html_offset(doc, html);
    let matrix = place
        .ctm
        .then_apply(&html_space(doc))
        .then_apply(&Matrix::translate(
            offset.left.to_f64(),
            offset.top.to_f64(),
        ));
    Some([matrix.a, matrix.b, matrix.c, matrix.d, matrix.e, matrix.f])
}

/// Give the `image` elements of an SVG file the pictures in their `data:`
/// URLs, the only ones a file used as an image may load (SVG Integration,
/// "secure static mode").
pub(super) fn load_pictures(document: &mut Document) {
    let mut pending = vec![document.root()];
    while let Some(node) = pending.pop() {
        pending.extend(document.children(node));
        let source = Source { doc: document };
        if source.name(node) != "image" {
            continue;
        }
        let Some(url) = source.link(node).map(str::to_owned) else {
            continue;
        };
        let Some(bytes) = strip_scheme(&url, "data:").and_then(data_url_bytes) else {
            continue;
        };
        let Some(file) = read_picture(|| crate::image_probe::probe(&bytes)) else {
            continue;
        };
        let content = file.map(|file| {
            // The text of the URL names the picture as well as its hash.
            let id = document.register_image_resource("", file.mime_type, url, bytes);
            ReplacedContent {
                resource: if file.mime_type == "image/svg+xml" {
                    ReplacedResourceKind::StaticSvg(id)
                } else {
                    ReplacedResourceKind::Image(id)
                },
                intrinsic_width: file.width,
                intrinsic_height: file.height,
                intrinsic_ratio: file.ratio,
            }
        });
        let tag = document.node(node).tag;
        debug_assert!(tag == ElementTag::Svg);
        document.set_replaced_content(node, content.ok());
    }
}
