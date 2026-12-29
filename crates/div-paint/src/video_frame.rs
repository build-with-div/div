//! A frame of video: made from pixels that an application hands over, and
//! drawn into the box of its element.

use crate::canvas_frame::{canvas_frame, canvas_frame_image};
use crate::painter::{
    build_clip_rrect, keeps_pixels, paint_overflow_clip_axes, replaced_object_rect,
    resource_content_rect,
};
use crate::replaced_clip::clip_reference_box;
use div_dom::{CanvasFrame, Document};
use div_geometry::PhysicalOffset;
use div_layout::Fragment;
use div_style::ComputedStyle;
use skia_safe::canvas::SrcRectConstraint;
use skia_safe::{
    surfaces, AlphaType, Canvas, ClipOp, ColorType, Contains, FilterMode, Image, ImageInfo, Matrix,
    MipmapMode, Paint, Rect, SamplingOptions,
};

/// The frame of `height` rows of `width` pixels, each four bytes: red, green,
/// blue and alpha in sRGB, not multiplied by alpha. A row starts `stride`
/// bytes after the one before. It copies the pixels, on whichever thread
/// calls it. `None` for an empty size, one that is too large, or fewer bytes
/// than it needs.
pub fn video_frame(width: u32, height: u32, stride: usize, rgba: &[u8]) -> Option<CanvasFrame> {
    let size = (i32::try_from(width).ok()?, i32::try_from(height).ok()?);
    let row = (width as usize).checked_mul(4)?;
    if size.0 == 0 || size.1 == 0 || stride < row {
        return None;
    }
    let length = stride.checked_mul(height as usize - 1)?.checked_add(row)?;
    let rgba = rgba.get(..length)?;
    crate::initialize_skia();
    let is_opaque = rgba
        .chunks(stride)
        .all(|line| line[..row].chunks_exact(4).all(|pixel| pixel[3] == 255));
    // Scaling mixes neighbours, which is right only for multiplied pixels.
    // The native order of the channels has the filter that Chromium's frames
    // show.
    let (given, kept) = if is_opaque {
        (AlphaType::Opaque, AlphaType::Opaque)
    } else {
        (AlphaType::Unpremul, AlphaType::Premul)
    };
    let mut surface = surfaces::raster(&ImageInfo::new_n32(size, kept, None), None, None)?;
    let info = ImageInfo::new(size, ColorType::RGBA8888, given, None);
    if !surface.canvas().write_pixels(&info, rgba, stride, (0, 0)) {
        return None;
    }
    Some(canvas_frame(surface.image_snapshot()))
}

/// The picture in a frame, for a canvas that draws it.
pub fn video_frame_image(frame: &CanvasFrame) -> Option<Image> {
    canvas_frame_image(frame).cloned()
}

/// Draw the frame of a `video` element into its content box.
///
/// Its edges are whole device pixels: the nearest one to the picture's
/// corner, and from there the picture's size, rounded by itself. So a picture
/// 50.625 pixels high is 51 high wherever it is. The clip of the box has whole
/// pixels too (`crates/divui/tests/video_oracle.rs` has the recordings).
pub(crate) fn paint_video_frame(
    canvas: &Canvas,
    fragment: &Fragment,
    doc: &Document,
    style: &ComputedStyle,
    abs_offset: PhysicalOffset,
    opacity: f32,
) {
    let Some(image) = doc
        .video_frame(fragment.node_id)
        .and_then(canvas_frame_image)
    else {
        return;
    };
    let content = resource_content_rect(fragment, abs_offset);
    if content.is_empty() {
        return;
    }
    let (x, y, width, height) = replaced_object_rect(
        style,
        content,
        doc.zoomed(image.width() as f32),
        doc.zoomed(image.height() as f32),
    );
    let scale = style.device_scale_factor.max(f64::EPSILON);
    let nearest = |value: f32| (f64::from(value) * scale + 0.5).floor() as f32;
    let whole = |x: f32, y: f32, width: f32, height: f32| {
        Rect::from_xywh(nearest(x), nearest(y), nearest(width), nearest(height))
    };
    let picture = whole(x, y, width, height);
    if picture.is_empty() {
        return;
    }

    canvas.save();
    let (clip_x, clip_y) = paint_overflow_clip_axes(fragment, style, doc);
    let clip_box = clip_reference_box(fragment, style.overflow_clip_box, content);
    let margin = style.overflow_clip_margin;
    let is_rounded = style.has_border_radius() && !fragment.ignore_border_radius;
    if clip_x && clip_y && is_rounded {
        let edge = |value: f32| (f64::from(nearest(value)) / scale) as f32;
        let clip = build_clip_rrect(
            &Rect::from_ltrb(
                edge(clip_box.left - margin),
                edge(clip_box.top - margin),
                edge(clip_box.right + margin),
                edge(clip_box.bottom + margin),
            ),
            fragment,
            style,
            style.overflow_clip_box,
            margin,
            margin,
        );
        canvas.clip_rrect(clip, ClipOp::Intersect, true);
    }
    // From here on in the device pixels of the page, which keeps the filter's
    // sample positions exact.
    let to_page = (1.0 / scale) as f32;
    canvas.scale((to_page, to_page));
    let matrix = canvas.local_to_device_as_3x3();
    // Only a picture that is turned or skewed has soft edges.
    let is_upright = matrix.is_scale_translate();
    if let Some(snap) = is_upright
        .then(|| snap_to_device(&matrix, picture))
        .flatten()
    {
        canvas.concat(&snap);
    }
    if (clip_x || clip_y) && !(clip_x && clip_y && is_rounded) {
        // The box keeps the fraction of its place and has a whole size. Then
        // each edge, with the margin, goes to the nearest pixel.
        let edges = |start: f32, length: f32| {
            let end = f64::from(start + margin) * scale + f64::from(nearest(length));
            (nearest(start - margin), (end + 0.5).floor() as f32)
        };
        let (left, right) = edges(clip_box.left, clip_box.width());
        let (top, bottom) = edges(clip_box.top, clip_box.height());
        let mut area = Rect::from_ltrb(left, top, right, bottom);
        // An axis that is not clipped has room for the whole picture.
        if !clip_x {
            (area.left, area.right) = (picture.left, picture.right);
        }
        if !clip_y {
            (area.top, area.bottom) = (picture.top, picture.bottom);
        }
        if !area.contains(picture) {
            canvas.clip_rect(area, ClipOp::Intersect, !is_upright);
        }
    }
    let mut paint = Paint::default();
    paint.set_anti_alias(!is_upright);
    paint.set_alpha_f(opacity);
    let filter = if keeps_pixels(style) {
        FilterMode::Nearest
    } else {
        FilterMode::Linear
    };
    canvas.draw_image_rect_with_sampling_options(
        image,
        Some((
            &Rect::from_iwh(image.width(), image.height()),
            SrcRectConstraint::Strict,
        )),
        picture,
        SamplingOptions::new(filter, MipmapMode::None),
        &paint,
    );
    canvas.restore();
}

/// What to apply before `matrix`, which only scales and moves, so that
/// `picture` gets to whole pixels of the device by the rule of
/// [`paint_video_frame`]. `None` if nothing is left of it.
fn snap_to_device(matrix: &Matrix, picture: Rect) -> Option<Matrix> {
    let (placed, _) = matrix.map_rect(picture);
    let nearest = |value: f32| (value + 0.5).floor();
    let snapped = Rect::from_xywh(
        nearest(placed.left),
        nearest(placed.top),
        nearest(placed.width()),
        nearest(placed.height()),
    );
    if placed.is_empty() || snapped.is_empty() {
        return None;
    }
    let grow = (
        snapped.width() / placed.width(),
        snapped.height() / placed.height(),
    );
    let to_snapped = Matrix::scale_translate(
        grow,
        (
            snapped.left - placed.left * grow.0,
            snapped.top - placed.top * grow.1,
        ),
    );
    Some(Matrix::concat(
        &matrix.invert()?,
        &Matrix::concat(&to_snapped, matrix),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pixel(frame: &CanvasFrame, x: i32, y: i32) -> [u8; 4] {
        let image = video_frame_image(frame).unwrap();
        let info = ImageInfo::new((1, 1), ColorType::RGBA8888, AlphaType::Unpremul, None);
        let mut pixel = [0; 4];
        assert!(image.read_pixels(
            &info,
            &mut pixel,
            4,
            (x, y),
            skia_safe::image::CachingHint::Disallow
        ));
        pixel
    }

    #[test]
    fn rows_can_be_longer_than_the_picture() {
        // Two rows of one pixel with a spare pixel between them.
        let bytes = [1, 2, 3, 255, 9, 9, 9, 9, 4, 5, 6, 255];
        let frame = video_frame(1, 2, 8, &bytes).unwrap();
        assert_eq!(pixel(&frame, 0, 0), [1, 2, 3, 255]);
        assert_eq!(pixel(&frame, 0, 1), [4, 5, 6, 255]);
        // The spare bytes do not make the picture transparent.
        let image = video_frame_image(&frame).unwrap();
        assert_eq!(image.alpha_type(), AlphaType::Opaque);
    }

    #[test]
    fn a_transparent_pixel_is_multiplied_by_its_alpha() {
        let frame = video_frame(2, 1, 8, &[255, 0, 0, 255, 255, 0, 0, 0]).unwrap();
        assert_eq!(pixel(&frame, 0, 0), [255, 0, 0, 255]);
        assert_eq!(pixel(&frame, 1, 0), [0, 0, 0, 0]);
        let image = video_frame_image(&frame).unwrap();
        assert_eq!(image.alpha_type(), AlphaType::Premul);
    }

    #[test]
    fn sizes_that_do_not_fit_the_bytes_are_refused() {
        let bytes = [0; 16];
        assert!(video_frame(2, 2, 8, &bytes).is_some());
        for (width, height, stride) in [
            (0, 2, 8),
            (2, 0, 8),
            (2, 2, 7),
            (2, 3, 8),
            (3, 2, 12),
            (u32::MAX, 1, usize::MAX),
            (1, u32::MAX, 4),
        ] {
            assert!(
                video_frame(width, height, stride, &bytes).is_none(),
                "{width}x{height} with {stride}"
            );
        }
    }
}
