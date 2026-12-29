//! `filter`, `backdrop-filter`, `mix-blend-mode`, `isolation` and `clip-path`
//! shapes: the layers an element's drawing goes through.

use div_dom::Document;
use div_layout::Fragment;
use div_style::{
    BackgroundPosition, ClipShape, ComputedStyle, FilterOperation, RadialGradientSize,
};
use skia_safe::{
    canvas::SaveLayerFlags, color_filters, image_filters, BlendMode, ClipOp, Color4f, ColorFilter,
    ImageFilter, Matrix, Paint, Path, PathBuilder, PathFillType, Point, RRect, Rect, TileMode,
};

type Canvas = dyn crate::paint_record::PaintCanvas;

/// The matrix of a colour function (Filter Effects 1, section 13), by rows:
/// red, green, blue and an offset.
fn color_matrix(operation: &FilterOperation) -> Option<[[f32; 4]; 3]> {
    use FilterOperation as F;
    let linear = |slope: f32, offset: f32| {
        [
            [slope, 0.0, 0.0, offset],
            [0.0, slope, 0.0, offset],
            [0.0, 0.0, slope, offset],
        ]
    };
    Some(match *operation {
        F::Brightness(amount) => linear(amount, 0.0),
        F::Contrast(amount) => linear(amount, 0.5 - 0.5 * amount),
        F::Invert(amount) => linear(1.0 - 2.0 * amount, amount),
        F::Grayscale(amount) => {
            let rest = 1.0 - amount;
            [
                [
                    0.2126 + 0.7874 * rest,
                    0.7152 - 0.7152 * rest,
                    0.0722 - 0.0722 * rest,
                    0.0,
                ],
                [
                    0.2126 - 0.2126 * rest,
                    0.7152 + 0.2848 * rest,
                    0.0722 - 0.0722 * rest,
                    0.0,
                ],
                [
                    0.2126 - 0.2126 * rest,
                    0.7152 - 0.7152 * rest,
                    0.0722 + 0.9278 * rest,
                    0.0,
                ],
            ]
        }
        F::Sepia(amount) => {
            let rest = 1.0 - amount;
            [
                [
                    0.393 + 0.607 * rest,
                    0.769 - 0.769 * rest,
                    0.189 - 0.189 * rest,
                    0.0,
                ],
                [
                    0.349 - 0.349 * rest,
                    0.686 + 0.314 * rest,
                    0.168 - 0.168 * rest,
                    0.0,
                ],
                [
                    0.272 - 0.272 * rest,
                    0.534 - 0.534 * rest,
                    0.131 + 0.869 * rest,
                    0.0,
                ],
            ]
        }
        F::Saturate(s) => [
            [0.213 + 0.787 * s, 0.715 - 0.715 * s, 0.072 - 0.072 * s, 0.0],
            [0.213 - 0.213 * s, 0.715 + 0.285 * s, 0.072 - 0.072 * s, 0.0],
            [0.213 - 0.213 * s, 0.715 - 0.715 * s, 0.072 + 0.928 * s, 0.0],
        ],
        F::HueRotate(degrees) => {
            let (sin, cos) = degrees.to_radians().sin_cos();
            [
                [
                    0.213 + cos * 0.787 - sin * 0.213,
                    0.715 - cos * 0.715 - sin * 0.715,
                    0.072 - cos * 0.072 + sin * 0.928,
                    0.0,
                ],
                [
                    0.213 - cos * 0.213 + sin * 0.143,
                    0.715 + cos * 0.285 + sin * 0.140,
                    0.072 - cos * 0.072 - sin * 0.283,
                    0.0,
                ],
                [
                    0.213 - cos * 0.213 - sin * 0.787,
                    0.715 - cos * 0.715 + sin * 0.715,
                    0.072 + cos * 0.928 + sin * 0.072,
                    0.0,
                ],
            ]
        }
        F::Blur(_) | F::Opacity(_) | F::DropShadow { .. } => return None,
    })
}

fn color_filter(operation: &FilterOperation) -> Option<ColorFilter> {
    let mut rows = [0.0; 20];
    rows[18] = 1.0;
    match color_matrix(operation) {
        Some(matrix) => {
            for (row, [red, green, blue, offset]) in matrix.into_iter().enumerate() {
                rows[row * 5..row * 5 + 5].copy_from_slice(&[red, green, blue, 0.0, offset]);
            }
        }
        None => {
            let FilterOperation::Opacity(amount) = operation else {
                return None;
            };
            (rows[0], rows[6], rows[12], rows[18]) = (1.0, 1.0, 1.0, *amount);
        }
    }
    Some(color_filters::matrix_row_major(&rows, None))
}

/// The operations one after another. A backdrop's blur mirrors the pixels at
/// the edge of its `area`; an element's own drawing ends in transparency.
fn image_filter(operations: &[FilterOperation], area: Option<Rect>) -> Option<ImageFilter> {
    let mut filter = None;
    for operation in operations {
        filter = match operation {
            FilterOperation::Blur(radius) if *radius <= 0.0 => filter,
            FilterOperation::Blur(radius) => match area {
                Some(area) => {
                    image_filters::blur((*radius, *radius), TileMode::Mirror, filter, area)
                }
                None => image_filters::blur((*radius, *radius), TileMode::Decal, filter, None),
            },
            FilterOperation::DropShadow { x, y, blur, color } => image_filters::drop_shadow(
                (*x, *y),
                (*blur, *blur),
                Color4f::new(color.r, color.g, color.b, color.a),
                None,
                filter,
                None,
            ),
            other => match color_filter(other) {
                Some(color) => image_filters::color_filter(color, filter, None),
                None => filter,
            },
        };
    }
    filter
}

pub(crate) fn blend_mode(mode: div_style::BlendMode) -> BlendMode {
    use div_style::BlendMode as B;
    match mode {
        B::Normal => BlendMode::SrcOver,
        B::Multiply => BlendMode::Multiply,
        B::Screen => BlendMode::Screen,
        B::Overlay => BlendMode::Overlay,
        B::Darken => BlendMode::Darken,
        B::Lighten => BlendMode::Lighten,
        B::ColorDodge => BlendMode::ColorDodge,
        B::ColorBurn => BlendMode::ColorBurn,
        B::HardLight => BlendMode::HardLight,
        B::SoftLight => BlendMode::SoftLight,
        B::Difference => BlendMode::Difference,
        B::Exclusion => BlendMode::Exclusion,
        B::Hue => BlendMode::Hue,
        B::Saturation => BlendMode::Saturation,
        B::Color => BlendMode::Color,
        B::Luminosity => BlendMode::Luminosity,
        B::PlusLighter => BlendMode::Plus,
    }
}

/// Whether something inside `fragment`, up to the next stacking context,
/// blends with what is under it: the fragment's own stacking context is then
/// a group of its own (Compositing and Blending 1, section 3.1).
fn holds_blending(fragment: &Fragment, doc: &Document) -> bool {
    fragment.children.iter().any(|child| {
        // A line or an anonymous box may have no node, and has no effect.
        if !child.owns_element_box() {
            return holds_blending(child, doc);
        }
        let style = &doc.node(child.node_id).style;
        style.mix_blend_mode != div_style::BlendMode::Normal
            || !creates_group(style) && holds_blending(child, doc)
    })
}

fn creates_group(style: &ComputedStyle) -> bool {
    style.has_compositing_effect()
        || style.has_filter()
        || style.has_transform()
        || style.opacity < 1.0
        || style.z_index.is_some() && style.position != div_style::Position::Static
}

/// The one filter of an SVG element: what `filter` and the properties of its
/// functions say, in the units of `style`.
pub(crate) fn element_filter(style: &ComputedStyle) -> Option<ImageFilter> {
    let mut operations = Vec::new();
    if style.filter_blur > 0.0 {
        operations.push(FilterOperation::Blur(style.filter_blur));
    }
    if style.filter_grayscale > 0.0 {
        operations.push(FilterOperation::Grayscale(style.filter_grayscale));
    }
    operations.extend(style.filter.iter().cloned());
    image_filter(&operations, None)
}

/// How many layers [`begin`] opened, and what they leave to the caller.
pub(crate) struct Effects {
    layers: usize,
    /// The opacity is already part of a layer.
    pub(crate) owns_opacity: bool,
}

/// Whether nothing in `fragment` draws outside its boxes: no text, shadow,
/// outline, picture, transform or generated drawing.
fn boxes_only(fragment: &Fragment, doc: &Document) -> bool {
    if fragment.kind != div_layout::FragmentKind::Box || fragment.node_id.is_none() {
        return false;
    }
    let style = &doc.node(fragment.node_id).style;
    style.box_shadow.is_empty()
        && !style.has_outline()
        && style.border_image.is_none()
        && fragment.children.iter().all(|child| {
            boxes_only(child, doc) && {
                let style = &doc.node(child.node_id).style;
                !style.has_compositing_effect() && !style.has_transform()
            }
        })
}

/// The union of the border boxes in `fragment`, which is at `origin`.
fn boxes(fragment: &Fragment, origin: Point) -> Rect {
    let mut area = Rect::from_xywh(
        origin.x,
        origin.y,
        fragment.size.width.to_f32(),
        fragment.size.height.to_f32(),
    );
    for child in &fragment.children {
        let offset = Point::new(
            origin.x + child.offset.left.to_f32(),
            origin.y + child.offset.top.to_f32(),
        );
        area.join(boxes(child, offset));
    }
    area
}

/// Open the layers around everything `fragment` draws.
pub(crate) fn begin(
    canvas: &Canvas,
    fragment: &Fragment,
    doc: &Document,
    style: &ComputedStyle,
    border_box: Rect,
    radii: &[Point; 4],
) -> Effects {
    let mut effects = Effects {
        layers: 0,
        owns_opacity: false,
    };
    if !fragment.owns_element_box() {
        return effects;
    }
    if !style.has_compositing_effect() {
        // Only a style sheet that blends at all makes this look further.
        if creates_group(style) && div_style::any_style_blends() && holds_blending(fragment, doc) {
            canvas.save_layer_owned(None, None, SaveLayerFlags::empty());
            effects.layers += 1;
        }
        return effects;
    }
    let backdrop = image_filter(&style.backdrop_filter, Some(border_box));
    let blends = style.mix_blend_mode != div_style::BlendMode::Normal;
    let isolated = style.isolation == div_style::Isolation::Isolate;
    if blends || isolated || backdrop.is_some() {
        let mut paint = Paint::default();
        paint.set_blend_mode(blend_mode(style.mix_blend_mode));
        if let Some(backdrop) = &backdrop {
            paint.set_alpha_f(style.opacity);
            effects.owns_opacity = true;
            let flags = crate::layer_text::backdrop_flags(canvas);
            canvas.save_layer_backdrop(&paint, backdrop, border_box, flags);
            clear_outside(canvas, RRect::new_rect_radii(border_box, radii));
        } else {
            canvas.save_layer_owned(None, Some(&paint), SaveLayerFlags::empty());
        }
        effects.layers += 1;
    }
    if let Some(shape) = style.clip_path.shape() {
        canvas.save();
        effects.layers += 1;
        if let ClipShape::Box(area) = shape {
            let shape = box_shape(*area, style, fragment, border_box);
            canvas.clip_rrect(shape, ClipOp::Intersect, true);
        } else {
            canvas.clip_path(&clip_shape(shape, border_box), ClipOp::Intersect, true);
        }
    }
    if let Some(filter) = image_filter(&style.filter, None) {
        let mut paint = Paint::default();
        paint.set_image_filter(filter);
        // A gradient's dither noise starts at the layer's corner.
        let bounds = boxes_only(fragment, doc)
            .then(|| boxes(fragment, Point::new(border_box.left, border_box.top)));
        canvas.save_layer_owned(bounds, Some(&paint), SaveLayerFlags::empty());
        effects.layers += 1;
    }
    effects
}

/// The filtered backdrop shows inside the border's edge only.
fn clear_outside(canvas: &Canvas, edge: RRect) {
    let mut clear = Paint::default();
    clear.set_blend_mode(BlendMode::Clear);
    canvas.save();
    canvas.clip_rrect(edge, ClipOp::Difference, true);
    if let Some(bounds) = canvas.local_clip_bounds() {
        canvas.draw_rect(bounds, &clear);
    }
    canvas.restore();
}

/// Open the layer of a `::backdrop` that filters what is behind its box
/// `area`. The layer has the box's opacity. Returns whether there is one.
pub(crate) fn begin_backdrop_box(canvas: &Canvas, style: &ComputedStyle, area: Rect) -> bool {
    let Some(filter) = image_filter(&style.backdrop_filter, Some(area)) else {
        return false;
    };
    let mut paint = Paint::default();
    paint.set_alpha_f(style.opacity);
    canvas.save_layer_backdrop(&paint, &filter, area, SaveLayerFlags::empty());
    clear_outside(canvas, RRect::new_rect(area));
    true
}

/// Close the layers.
pub(crate) fn end(canvas: &Canvas, effects: &Effects) {
    for _ in 0..effects.layers {
        canvas.restore();
    }
}

/// A length or percentage in pixels.
fn used(length: impl std::borrow::Borrow<div_geometry::Length>, basis: f32) -> f32 {
    let length = length.borrow();
    crate::painter::resolve_background_length(length, basis, length.value())
}

/// Whether the stops of a gradient differ in their alpha, which is when it
/// shows that colours are multiplied by it before they are mixed (CSS Images
/// 4, section 3.4.2).
pub(crate) fn has_mixed_alpha(
    stops: &[div_style::GradientStop],
    current: &div_style::Color,
) -> bool {
    let mut alphas = stops.iter().map(|stop| stop.color.resolve(current).a);
    let first = alphas.next();
    alphas.any(|alpha| Some(alpha) != first)
}

/// The box `area` names, with its corners.
fn box_shape(
    area: div_style::BackgroundClip,
    style: &ComputedStyle,
    fragment: &Fragment,
    border_box: Rect,
) -> RRect {
    let area = crate::painter::background_box_rect(area, border_box, Some(fragment));
    let radii = crate::painter::background_clip_radii(style, Some(fragment), border_box, area);
    RRect::new_rect_radii(area, &radii)
}

/// What the shape in an element's `clip-path` leaves of its box, for the
/// pointer.
pub(crate) fn clip_region(doc: &Document, fragment: &Fragment, border_box: Rect) -> Option<Path> {
    let style = &doc.node(fragment.node_id).style;
    Some(match style.clip_path.shape()? {
        ClipShape::Box(area) => Path::rrect(box_shape(*area, style, fragment, border_box), None),
        shape => clip_shape(shape, border_box),
    })
}

fn clip_shape(shape: &ClipShape, area: Rect) -> Path {
    let (width, height) = (area.width(), area.height());
    let point = |(x, y): (BackgroundPosition, BackgroundPosition)| {
        Point::new(along(x, area.left, width), along(y, area.top, height))
    };
    // The distance from the centre to the nearest or farthest side.
    let to_side = |size: &RadialGradientSize, center: f32, start: f32, length: f32| {
        let (before, after) = ((center - start).abs(), (start + length - center).abs());
        match size {
            RadialGradientSize::FarthestSide => before.max(after),
            _ => before.min(after),
        }
    };
    let mut path = PathBuilder::new();
    match shape {
        ClipShape::Inset { offsets, radii } => {
            let [top, right, bottom, left] = offsets;
            let mut left = used(left, width);
            let mut right = used(right, width);
            let mut top = used(top, height);
            let mut bottom = used(bottom, height);
            // Offsets that meet shrink in proportion (CSS Shapes 1).
            let shrink = |start: &mut f32, end: &mut f32, length: f32| {
                let sum = *start + *end;
                if sum > length && sum > 0.0 {
                    *start *= length / sum;
                    *end = length - *start;
                }
            };
            shrink(&mut left, &mut right, width);
            shrink(&mut top, &mut bottom, height);
            let rect = Rect::from_ltrb(
                area.left + left,
                area.top + top,
                area.right - right,
                area.bottom - bottom,
            );
            let mut corners =
                radii.map(|(x, y)| Point::new(used(x, width).max(0.0), used(y, height).max(0.0)));
            // Corners that meet shrink together (CSS Backgrounds 3, 5.5).
            let [a, b, c, d] = corners;
            let factor = [
                (a.x + b.x, rect.width()),
                (d.x + c.x, rect.width()),
                (a.y + d.y, rect.height()),
                (b.y + c.y, rect.height()),
            ]
            .into_iter()
            .filter(|(sum, _)| *sum > 0.0)
            .map(|(sum, side)| side / sum)
            .fold(1.0_f32, f32::min);
            for corner in &mut corners {
                *corner = Point::new(corner.x * factor, corner.y * factor);
            }
            path.add_rrect(RRect::new_rect_radii(rect, &corners), None, None);
        }
        ClipShape::Circle { radius, center } => {
            let center = point(*center);
            let radius = match radius {
                // A percentage is of the box's diagonal over the root of two.
                RadialGradientSize::Explicit(radius, _) => {
                    used(radius, width.hypot(height) / std::f32::consts::SQRT_2)
                }
                side => {
                    let x = to_side(side, center.x, area.left, width);
                    let y = to_side(side, center.y, area.top, height);
                    match side {
                        RadialGradientSize::FarthestSide => x.max(y),
                        _ => x.min(y),
                    }
                }
            };
            path.add_circle(center, radius.max(0.0), None);
        }
        ClipShape::Ellipse { radii, center } => {
            let center = point(*center);
            let radius = |size: &RadialGradientSize, center: f32, start: f32, length: f32| {
                match size {
                    RadialGradientSize::Explicit(radius, _) => used(radius, length),
                    side => to_side(side, center, start, length),
                }
                .max(0.0)
            };
            let x = radius(&radii.0, center.x, area.left, width);
            let y = radius(&radii.1, center.y, area.top, height);
            path.add_oval(
                Rect::from_ltrb(center.x - x, center.y - y, center.x + x, center.y + y),
                None,
                None,
            );
        }
        ClipShape::Polygon { even_odd, points } => {
            for (index, (x, y)) in points.iter().enumerate() {
                let point = Point::new(area.left + used(x, width), area.top + used(y, height));
                if index == 0 {
                    path.move_to(point);
                } else {
                    path.line_to(point);
                }
            }
            path.close();
            if *even_odd {
                path.set_fill_type(PathFillType::EvenOdd);
            }
        }
        ClipShape::Path {
            even_odd,
            data,
            scale,
        } => {
            let mut to_box = Matrix::translate((area.left, area.top));
            to_box.pre_scale((*scale, *scale), None);
            let data = div_svg::PathData::parse(data);
            let rule = if *even_odd {
                PathFillType::EvenOdd
            } else {
                PathFillType::Winding
            };
            return div_svg::geometry::path_from_data(&data)
                .with_transform(&to_box)
                .with_fill_type(rule);
        }
        // Drawn with its corners by the caller.
        ClipShape::Box(_) => {
            path.add_rect(area, None, None);
        }
    }
    path.detach()
}

fn along(position: BackgroundPosition, start: f32, length: f32) -> f32 {
    match position {
        BackgroundPosition::Percent(percent) => start + length * percent / 100.0,
        BackgroundPosition::Length(value) => start + used(value, length),
        BackgroundPosition::Edge { end, offset } => {
            let offset = used(offset, length);
            if end {
                start + length - offset
            } else {
                start + offset
            }
        }
    }
}
