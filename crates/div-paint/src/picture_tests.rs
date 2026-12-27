//! Pictures drawn far larger than the window, backgrounds of very many tiles
//! and the bitmaps of rotated promoted boxes.

use super::*;
use div_dom::{ReplacedContent, ReplacedResourceKind};
use div_style::{BoxShadow, ImageResourceId, Transform2D};
use skia_safe::{Data, EncodedImageFormat, Surface};

fn surface(width: i32, height: i32) -> Surface {
    let mut surface = surfaces::raster_n32_premul((width, height)).expect("surface");
    surface.canvas().clear(skia_safe::Color::WHITE);
    surface
}

/// The pixels in a rectangle of a surface.
fn pixels_in(surface: &mut Surface, area: IRect) -> Vec<u8> {
    let info = ImageInfo::new_n32_premul((area.width(), area.height()), None);
    let row = area.width() as usize * 4;
    let mut pixels = vec![0; row * area.height() as usize];
    assert!(surface.read_pixels(&info, &mut pixels, row, (area.left, area.top)));
    pixels
}

fn all_pixels(surface: &mut Surface) -> Vec<u8> {
    let area = IRect::from_wh(surface.width(), surface.height());
    pixels_in(surface, area)
}

/// A picture of uneven texels, some of them translucent.
fn register_noise(
    doc: &mut Document,
    (width, height): (i32, i32),
    format: EncodedImageFormat,
) -> ImageResourceId {
    let mut state = 0x9e37_79b9_u32;
    let mut pixels = Vec::new();
    for _ in 0..width * height {
        state = state.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        let [red, green, blue, alpha] = state.rotate_left(13).to_le_bytes();
        let alpha = if format == EncodedImageFormat::JPEG {
            255
        } else {
            alpha | 0x40
        };
        pixels.extend([red, green, blue, alpha]);
    }
    let info = ImageInfo::new(
        (width, height),
        ColorType::RGBA8888,
        AlphaType::Unpremul,
        None,
    );
    let image =
        skia_safe::images::raster_from_data(&info, Data::new_copy(&pixels), width as usize * 4)
            .expect("image");
    let encoded = image.encode(None, format, Some(95)).expect("encoded image");
    let kind = if format == EncodedImageFormat::JPEG {
        "jpeg"
    } else {
        "png"
    };
    let name = format!("noise-{width}x{height}.{kind}");
    doc.register_image_resource(
        &name,
        &format!("image/{kind}"),
        &name,
        encoded.as_bytes().to_vec(),
    )
}

/// An `img` box of `size` with a picture of `natural` pixels.
fn picture_box(
    natural: (i32, i32),
    format: EncodedImageFormat,
    size: (i32, i32),
    scale: f64,
) -> (Document, Fragment) {
    let mut doc = Document::new();
    let node = doc.create_node(ElementTag::Image);
    doc.append_child(doc.root(), node);
    doc.update_resolved_style(node, |style| style.device_scale_factor = scale);
    let image = register_noise(&mut doc, natural, format);
    doc.node_mut(node).replaced = Some(ReplacedContent {
        resource: ReplacedResourceKind::Image(image),
        intrinsic_width: Some(natural.0 as f32),
        intrinsic_height: Some(natural.1 as f32),
        intrinsic_ratio: Some((natural.0 as f32, natural.1 as f32)),
    });
    let size = PhysicalSize::new(LayoutUnit::from_i32(size.0), LayoutUnit::from_i32(size.1));
    let fragment = Fragment::new_box(node, size);
    (doc, fragment)
}

fn paint_picture(surface: &mut Surface, doc: &Document, fragment: &Fragment, scale: f64) {
    surface.canvas().scale((scale as f32, scale as f32));
    paint_replaced_content(
        surface.canvas(),
        fragment,
        doc,
        &doc.node(fragment.node_id).style,
        PhysicalOffset::zero(),
        1.0,
    );
}

#[test]
fn a_huge_picture_in_a_small_view_has_the_pixels_of_the_whole_one() {
    // 3,000 by 1,500 pixels are more than are always made as a whole.
    let window = IRect::from_xywh(1_417, 803, 200, 150);
    for format in [EncodedImageFormat::PNG, EncodedImageFormat::JPEG] {
        for (scale, size) in [
            (1.0, (3_000, 1_500)),
            (1.25, (2_401, 1_203)),
            (1.5, (2_001, 1_001)),
            (2.0, (1_500, 750)),
        ] {
            let (doc, fragment) = picture_box((90, 70), format, size, scale);
            let mut whole = surface(3_004, 1_506);
            paint_picture(&mut whole, &doc, &fragment, scale);
            let mut view = surface(window.width(), window.height());
            view.canvas().translate((-window.left, -window.top));
            paint_picture(&mut view, &doc, &fragment, scale);
            let expected = pixels_in(&mut whole, window);
            assert!(expected
                .chunks_exact(4)
                .any(|pixel| pixel != &expected[..4]));
            assert!(
                all_pixels(&mut view) == expected,
                "{format:?} at scale {scale}"
            );
        }
    }
}

#[test]
fn a_picture_of_hundreds_of_millions_of_pixels_paints_what_shows() {
    // 16,000 by 12,000 pixels, 768 MB of them, of which 512 by 512 are made.
    let (doc, fragment) = picture_box((40, 30), EncodedImageFormat::PNG, (16_000, 12_000), 1.0);
    let mut view = surface(100, 100);
    view.canvas().translate((-600.0, -600.0));
    paint_picture(&mut view, &doc, &fragment, 1.0);
    // A texel is 400 pixels wide here, so this view has no hard edge.
    let pixels = all_pixels(&mut view);
    assert_ne!(pixels[..4], [255; 4]);

    // Inside a blur anything may show. Skia then samples the picture, as its
    // pixels are more than one patch may have.
    let whole = i64::from(16_000) * 12_000;
    assert!(whole > crate::image_resource::PATCH_PIXELS);
    let _filter = crate::visible_part::FilterScope::new(true);
    let mut blurred = surface(100, 100);
    blurred.canvas().translate((-600.0, -600.0));
    paint_picture(&mut blurred, &doc, &fragment, 1.0);
    let sampled = all_pixels(&mut blurred);
    assert!(pixels
        .iter()
        .zip(&sampled)
        .all(|(patch, sampled)| patch.abs_diff(*sampled) <= 24));
}

/// The style of a box with a repeated picture.
fn tiled_style(
    id: ImageResourceId,
    size: Option<(f32, f32)>,
    scale: f64,
    edit: impl FnOnce(&mut BackgroundLayer),
) -> ComputedStyle {
    let mut layer = BackgroundLayer::new(CssImage::Raster(id.into()));
    if let Some((width, height)) = size {
        layer.size = BackgroundSize::Explicit(
            div_geometry::Length::px(width),
            div_geometry::Length::px(height),
        );
    }
    edit(&mut layer);
    let mut style = ComputedStyle::default();
    style.update_derived(|style| {
        style.device_scale_factor = scale;
        style.background_layers.push(layer);
    });
    style
}

fn paint_tiles(canvas: &Canvas, doc: &Document, style: &ComputedStyle, area: Rect) {
    paint_background_layers(canvas, doc, None, style, area, 0.75, None, false);
}

#[test]
fn only_the_visible_part_of_a_huge_picture_is_made() {
    let kept = crate::image_resource::kept_patch_bytes;
    // The view touches two steps of 512 pixels by one. The whole picture has
    // 3,000 by 1,500 pixels.
    let part = 1_024 * 512 * 4;
    let made = |paint: &dyn Fn(&mut Surface)| {
        let before = kept();
        let mut view = surface(200, 150);
        view.canvas().translate((-1_417.0, -803.0));
        paint(&mut view);
        kept() - before
    };
    for scale in [1.0, 1.5] {
        let size = ((3_000.0 / scale) as i32, (1_500.0 / scale) as i32);
        let (mut doc, fragment) = picture_box((90, 70), EncodedImageFormat::PNG, size, scale);
        let bytes = made(&|view| paint_picture(view, &doc, &fragment, scale));
        assert!((part..part + 4_096).contains(&bytes), "img at {scale}");

        let id = register_noise(&mut doc, (91, 70), EncodedImageFormat::PNG);
        let size = (size.0 as f32, size.1 as f32);
        let style = tiled_style(id, Some(size), scale, |layer| {
            layer.repeat_x = BackgroundRepeat::NoRepeat;
            layer.repeat_y = BackgroundRepeat::NoRepeat;
        });
        let bytes = made(&|view| {
            view.canvas().scale((scale as f32, scale as f32));
            paint_tiles(view.canvas(), &doc, &style, Rect::from_wh(size.0, size.1));
        });
        assert!(
            (part..part + 4_096).contains(&bytes),
            "background at {scale}"
        );
    }
}

#[test]
fn many_tiles_at_once_have_the_pixels_of_each_tile_on_its_own() {
    let mut doc = Document::new();
    let mut compared = 0;
    for natural in [(2, 2), (8, 5), (16, 16)] {
        let id = register_noise(&mut doc, natural, EncodedImageFormat::PNG);
        let natural = (natural.0 as f32, natural.1 as f32);
        for scale in [1.0, 1.25, 1.5, 2.0] {
            for tile in [natural, (0.5, 0.75), (3.3, 2.0), (7.0, 9.6), (12.5, 4.0)] {
                if tile.0 < 1.0 && natural != (2.0, 2.0) {
                    continue;
                }
                for (repeat_x, repeat_y) in [
                    (BackgroundRepeat::Repeat, BackgroundRepeat::Repeat),
                    (BackgroundRepeat::Repeat, BackgroundRepeat::Round),
                    (BackgroundRepeat::Repeat, BackgroundRepeat::NoRepeat),
                    (BackgroundRepeat::NoRepeat, BackgroundRepeat::Repeat),
                ] {
                    for clip in [
                        // Across 254 and 508, where Chromium starts new raster
                        // tiles.
                        Rect::new(230.0, 236.0, 277.0, 280.0),
                        Rect::new(231.4, 233.2, 278.7, 277.5),
                    ] {
                        let device = scale as f32;
                        let style = tiled_style(id, Some(tile), scale, |_| {});
                        let origin = Point::new(clip.left + 1.25, clip.top + 0.5);
                        let starts = |repeat, clip: (f32, f32), origin, size| {
                            let area = clip.1 - clip.0;
                            axis_tiles(repeat, clip.0, clip.1, clip.0, area, origin, size, || None)
                        };
                        let xs = starts(repeat_x, (clip.left, clip.right), origin.x, tile.0);
                        let ys = starts(repeat_y, (clip.top, clip.bottom), origin.y, tile.1);
                        let repeat = |square_analytic_coverage| RasterTileRepeat {
                            wrap_x: repeat_x != BackgroundRepeat::NoRepeat,
                            wrap_y: repeat_y != BackgroundRepeat::NoRepeat,
                            wrap_at_integral_scale_x: repeat_x == BackgroundRepeat::Repeat,
                            wrap_at_integral_scale_y: repeat_y == BackgroundRepeat::Repeat,
                            origin: Some(origin),
                            coverage_bounds: Some(clip),
                            square_analytic_coverage,
                        };
                        for square in [true, false] {
                            let repeat = repeat(square);
                            let mut each = surface(600, 600);
                            each.canvas().scale((device, device));
                            for top in &ys {
                                for left in &xs {
                                    paint_css_image_tile(
                                        each.canvas(),
                                        &doc,
                                        &style,
                                        &CssImage::Raster(id.into()),
                                        Rect::from_xywh(*left, *top, tile.0, tile.1),
                                        repeat.wrap_x,
                                        repeat.wrap_y,
                                        repeat.wrap_at_integral_scale_x,
                                        repeat.wrap_at_integral_scale_y,
                                        repeat.origin,
                                        false,
                                        false,
                                        0.75,
                                        None,
                                        None,
                                        repeat.coverage_bounds,
                                        square,
                                    );
                                }
                            }
                            let mut at_once = surface(600, 600);
                            at_once.canvas().scale((device, device));
                            assert!(paint_many_raster_tiles(
                                at_once.canvas(),
                                &doc,
                                &style,
                                id,
                                &crate::image_resource::TileGrid {
                                    lefts: &xs,
                                    tops: &ys,
                                    tile,
                                },
                                &repeat,
                                clip,
                                0.75,
                            ));
                            assert!(
                                all_pixels(&mut each) == all_pixels(&mut at_once),
                                "{natural:?} as {tile:?} at {scale}, {repeat_x:?} {repeat_y:?}, \
                                 clip {clip:?}, {square}"
                            );
                            compared += 1;
                        }
                    }
                }
            }
        }
    }
    assert_eq!(compared, (3 * 5 - 2) * 4 * 4 * 2 * 2);
}

#[test]
fn a_small_pattern_on_a_window_is_one_draw() {
    let mut doc = Document::new();
    let id = register_noise(&mut doc, (2, 2), EncodedImageFormat::PNG);
    let operations = |style: &ComputedStyle, width: f32| {
        let mut recorder = PictureRecorder::new();
        let canvas = recorder.begin_recording(Rect::from_wh(1_920.0, 1_080.0), false);
        paint_tiles(canvas, &doc, style, Rect::from_wh(width, 32.0));
        let picture = recorder.finish_recording_as_picture(None).expect("picture");
        picture.approximate_op_count()
    };
    // 16 by 16 tiles are each their own draw, one more column of them is not.
    let own_size = tiled_style(id, None, 1.0, |_| {});
    assert!(operations(&own_size, 32.0) > MANY_TILES);
    assert!(operations(&own_size, 34.0) < 10);
    assert!(operations(&own_size, 1_920.0) < 10);
    let half_pixel = tiled_style(id, Some((0.5, 0.5)), 1.0, |_| {});
    assert!(operations(&half_pixel, 1_920.0) < 10);
    let mut pixelated = tiled_style(id, None, 1.0, |_| {});
    pixelated.update_derived(|style| style.image_rendering = div_style::ImageRendering::Pixelated);
    assert!(operations(&pixelated, 1_920.0) < 10);
}

thread_local! {
    /// Draws every tile of a background on its own, however many there are.
    pub(super) static EACH_TILE: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// Whether a background has the same pixels as with one draw for each tile.
fn compare_with_each_tile(doc: &Document, style: &ComputedStyle, area: Rect) -> bool {
    compare_under(&Matrix::new_identity(), doc, style, area)
}

/// The same under a transform.
fn compare_under(transform: &Matrix, doc: &Document, style: &ComputedStyle, area: Rect) -> bool {
    let device = style.device_scale_factor as f32;
    let paint = |each: bool| {
        EACH_TILE.set(each);
        let mut view = surface(260, 260);
        view.canvas().concat(transform);
        view.canvas().scale((device, device));
        paint_tiles(view.canvas(), doc, style, area);
        EACH_TILE.set(false);
        all_pixels(&mut view)
    };
    let expected = paint(true);
    assert!(expected.iter().any(|value| *value != 255));
    paint(false) == expected
}

#[test]
fn a_pixelated_pattern_has_the_same_pixels_as_its_tiles() {
    let mut doc = Document::new();
    for (natural, format) in [
        ((3, 2), EncodedImageFormat::PNG),
        ((3, 2), EncodedImageFormat::JPEG),
        ((5, 4), EncodedImageFormat::PNG),
    ] {
        let id = register_noise(&mut doc, natural, format);
        // Device pixels for each texel.
        for texel in [(1.0, 1.0), (2.0, 2.0), (1.0, 2.0), (3.0, 1.0), (1.5, 1.0)] {
            for scale in [1.0, 1.25, 1.5, 2.0] {
                let device = scale as f32;
                let tile = (
                    natural.0 as f32 * texel.0 / device,
                    natural.1 as f32 * texel.1 / device,
                );
                for area in [
                    Rect::from_xywh(4.0, 8.0, 120.0, 100.0),
                    Rect::from_xywh(4.4, 7.7, 119.3, 100.5),
                ] {
                    for repeat in [BackgroundRepeat::Repeat, BackgroundRepeat::Round] {
                        let mut style = tiled_style(id, Some(tile), scale, |layer| {
                            layer.repeat_x = repeat;
                            layer.repeat_y = repeat;
                        });
                        style.update_derived(|style| {
                            style.image_rendering = div_style::ImageRendering::Pixelated;
                        });
                        assert!(
                            compare_with_each_tile(&doc, &style, area),
                            "{natural:?} {format:?}, texels of {texel:?} at {scale}, {repeat:?}, \
                             {area:?}"
                        );
                    }
                }
            }
        }
    }
}

#[test]
fn a_background_of_many_tiles_has_the_pixels_of_each() {
    let mut doc = Document::new();
    for (natural, format) in [
        ((3, 2), EncodedImageFormat::PNG),
        ((8, 8), EncodedImageFormat::JPEG),
    ] {
        let id = register_noise(&mut doc, natural, format);
        for size in [None, Some((2.6, 3.1)), Some((4.0, 4.0))] {
            for scale in [1.0, 1.25, 1.5, 2.0] {
                for repeat in [
                    BackgroundRepeat::Repeat,
                    BackgroundRepeat::Round,
                    BackgroundRepeat::Space,
                ] {
                    for radius in [0.0, 9.0] {
                        let mut style = tiled_style(id, size, scale, |layer| {
                            layer.repeat_x = repeat;
                            layer.repeat_y = repeat;
                        });
                        style.update_derived(|style| {
                            style.border_top_left_radius = (radius, radius);
                            style.border_bottom_right_radius = (radius, radius);
                        });
                        for area in [
                            Rect::from_xywh(4.0, 8.0, 120.0, 100.0),
                            Rect::from_xywh(4.4, 7.7, 119.3, 100.5),
                        ] {
                            assert!(
                                compare_with_each_tile(&doc, &style, area),
                                "{natural:?} {format:?} as {size:?} at {scale}, {repeat:?}, \
                                 radius {radius}, {area:?}"
                            );
                        }
                    }
                }
            }
        }
    }
}

#[test]
fn many_tiles_under_a_transform_have_the_pixels_of_each() {
    let mut doc = Document::new();
    let id = register_noise(&mut doc, (5, 3), EncodedImageFormat::PNG);
    let area = Rect::from_xywh(4.4, 7.7, 119.3, 100.5);
    for transform in [
        Matrix::scale((1.3, 1.3)),
        Matrix::scale((0.7, 0.7)),
        Matrix::translate((0.4, 0.3)),
    ] {
        for scale in [1.0, 1.25, 1.5, 2.0] {
            for size in [None, Some((4.5, 4.5)), Some((3.4, 1.7))] {
                let style = tiled_style(id, size, scale, |_| {});
                assert!(
                    compare_under(&transform, &doc, &style, area),
                    "{size:?} at {scale} under {transform:?}"
                );
            }
        }
    }
}

#[test]
fn a_translucent_pixelated_pattern_in_a_rounded_box_has_the_pixels_of_its_tiles() {
    let mut doc = Document::new();
    let area = Rect::from_xywh(4.0, 8.0, 100.0, 96.0);
    for natural in [(2, 12), (8, 2), (1, 7), (1, 10)] {
        let id = register_noise(&mut doc, natural, EncodedImageFormat::PNG);
        for scale in [1.0, 2.0] {
            for radius in [0.0, 9.0] {
                let mut style = tiled_style(id, None, scale, |_| {});
                style.update_derived(|style| {
                    style.image_rendering = div_style::ImageRendering::Pixelated;
                    style.border_top_left_radius = (radius, radius);
                });
                assert!(
                    compare_with_each_tile(&doc, &style, area),
                    "{natural:?} at {scale}, radius {radius}"
                );
            }
        }
    }
}

#[test]
fn a_huge_background_in_a_small_view_has_the_pixels_of_the_whole_one() {
    let mut doc = Document::new();
    let window = IRect::from_xywh(1_417, 803, 200, 150);
    let edge = IRect::from_xywh(2_850, 1_400, 150, 106);
    for format in [EncodedImageFormat::PNG, EncodedImageFormat::JPEG] {
        let id = register_noise(&mut doc, (90, 70), format);
        for scale in [1.0, 1.25, 1.5, 2.0] {
            let device = scale as f32;
            for (left, top, repeat) in [
                (0.0, 0.0, BackgroundRepeat::NoRepeat),
                (0.3, 0.4, BackgroundRepeat::NoRepeat),
                (0.3, 0.4, BackgroundRepeat::Repeat),
            ] {
                let area = Rect::from_xywh(left, top, 2_990.0 / device, 1_490.0 / device);
                // Larger than the box, so the picture is cut on two sides.
                let size = (area.width() + 7.3, area.height() + 5.9);
                let style = tiled_style(id, Some(size), scale, |layer| {
                    layer.repeat_x = repeat;
                    layer.repeat_y = repeat;
                });
                let mut whole = surface(3_004, 1_506);
                {
                    // Inside a filter the visible part is not known.
                    let _filter = crate::visible_part::FilterScope::new(true);
                    whole.canvas().scale((device, device));
                    paint_tiles(whole.canvas(), &doc, &style, area);
                }
                for part in [window, edge] {
                    let mut view = surface(part.width(), part.height());
                    view.canvas().translate((-part.left, -part.top));
                    view.canvas().scale((device, device));
                    paint_tiles(view.canvas(), &doc, &style, area);
                    assert!(
                        all_pixels(&mut view) == pixels_in(&mut whole, part),
                        "{format:?} at {scale}, {repeat:?} from {left}, {part:?}"
                    );
                }
            }
        }
    }
}

#[test]
fn tiles_far_down_a_page_are_counted_not_stepped() {
    let starts = |repeat, from: f32, to: f32, tile, shown| {
        axis_tiles(repeat, from, to, from, to - from, from, tile, || shown)
    };
    // The last row of 400,000 rows of 48 device pixels, with tiles of one.
    let top = 19_199_952.0;
    let far = starts(BackgroundRepeat::Repeat, top, top + 48.0, 1.0, None);
    let last = far[far.len() - 1];
    assert!(far[0] == top && (top + 45.0..=top + 48.0).contains(&last));
    assert!(far.windows(2).all(|pair| pair[0] < pair[1]));
    // Where half of the start is odd, the list grew without an end instead.
    let far = starts(BackgroundRepeat::Repeat, top + 2.0, top + 50.0, 1.0, None);
    assert_eq!(far[0], top + 2.0);
    assert!(starts(BackgroundRepeat::Space, top, top + 48.0, 1.0, None).len() > 1);

    // Up to the limit all tiles are listed, past it those that show.
    let near = |tiles: f64, shown| {
        let end = tiles as f32;
        starts(BackgroundRepeat::Repeat, 0.0, end, 1.0, shown)
    };
    let view = Some((1_000.0, 1_100.0));
    assert_eq!(near(STEPPED_TILES, view).len(), STEPPED_TILES as usize);
    let shown = near(STEPPED_TILES + 1.0, view);
    assert_eq!((shown.len(), shown[0]), (100, 1_000.0));
    // A layer that repeats has two tiles even where neither shows.
    assert_eq!(near(STEPPED_TILES + 1.0, Some((-9.0, -5.0))), [0.0, 1.0]);
    let past = near(STEPPED_TILES + 1.0, Some((90_000.0, 90_100.0)));
    assert_eq!(past, [STEPPED_TILES as f32 - 1.0, STEPPED_TILES as f32]);
    // No list is longer than the limit for one axis.
    let tiny = |count: usize| {
        let tile = 1.0 / 64.0;
        starts(
            BackgroundRepeat::Repeat,
            0.0,
            count as f32 * tile,
            tile,
            None,
        )
        .len()
    };
    assert_eq!(tiny(AXIS_TILES), AXIS_TILES);
    assert_eq!(tiny(AXIS_TILES + 64), AXIS_TILES);
}

#[test]
fn counted_tiles_start_where_stepped_ones_do() {
    for (origin, period, tile) in [(3.0, 8.0, 8.0), (-700.0, 0.5, 0.5), (12.0, 7.0, 4.0)] {
        for clip in [(0.0, 100.0), (15.0, 16.0), (-31.0, 77.5)] {
            let stepped = repeated_starts(origin, period, tile, clip, || None);
            let counted = distant_starts(
                f64::from(origin),
                f64::from(period),
                f64::from(tile),
                (f64::from(clip.0), f64::from(clip.1)),
                None,
            );
            assert_eq!(stepped, counted, "{origin} {period} {tile} {clip:?}");
        }
    }
}

const QUARTER: Transform2D = Transform2D {
    a: 0.0,
    b: 1.0,
    c: -1.0,
    d: 0.0,
    e: 0.0,
    f: 0.0,
};

/// A 40 by 40 box, turned by a quarter, in a 120 by 120 window.
fn turned_card(
    will_change: bool,
    edit: impl FnOnce(&mut Document, NodeId, &mut Fragment),
) -> Vec<u8> {
    let mut doc = Document::new();
    let card = doc.create_node(ElementTag::Div);
    doc.append_child(doc.root(), card);
    doc.update_resolved_style(card, |style| {
        style.will_change_transform = will_change;
        style.background_color = Color::from_rgba8(40, 90, 200, 255);
        style.transform = QUARTER;
    });
    let size = PhysicalSize::new(LayoutUnit::from_i32(40), LayoutUnit::from_i32(40));
    let mut fragment = Fragment::new_box(card, size);
    edit(&mut doc, card, &mut fragment);
    let mut surface = surface(120, 120);
    let offset = PhysicalOffset::new(LayoutUnit::from_i32(40), LayoutUnit::from_i32(40));
    paint_fragment_tracked(surface.canvas(), &fragment, &doc, offset);
    all_pixels(&mut surface)
}

fn add_child(
    doc: &mut Document,
    parent: NodeId,
    fragment: &mut Fragment,
    place: (i32, i32, i32, i32),
    transform: Transform2D,
) {
    let child = doc.create_node(ElementTag::Div);
    doc.append_child(parent, child);
    doc.update_resolved_style(child, |style| {
        style.background_color = Color::from_rgba8(250, 180, 20, 255);
        style.transform = transform;
    });
    let (left, top, width, height) = place;
    let mut inner = Fragment::new_box(
        child,
        PhysicalSize::new(LayoutUnit::from_i32(width), LayoutUnit::from_i32(height)),
    );
    inner.offset = PhysicalOffset::new(LayoutUnit::from_i32(left), LayoutUnit::from_i32(top));
    fragment.children.push(inner);
}

fn moved(x: f32, y: f32) -> Transform2D {
    Transform2D {
        e: x,
        f: y,
        ..Transform2D::IDENTITY
    }
}

/// `will-change` announces a change and changes no ink (CSS Will Change 1,
/// section 3). A quarter turn puts every pixel of the bitmap on a pixel of the
/// window, so the box looks the same with and without it.
#[test]
fn a_turned_promoted_box_keeps_its_shadow_and_outline() {
    let plain = turned_card(true, |_, _, _| {});
    assert_eq!(plain, turned_card(false, |_, _, _| {}));
    let shadow = |doc: &mut Document, card, _: &mut Fragment| {
        doc.update_resolved_style(card, |style| {
            style.box_shadow.push(BoxShadow {
                offset_x: 0.0,
                offset_y: 15.0,
                blur_radius: 0.0,
                spread_radius: 4.0,
                color: Color::from_rgba8(0, 0, 0, 255),
                inset: false,
            });
        });
    };
    let expected = turned_card(false, shadow);
    assert_ne!(expected, plain);
    assert!(turned_card(true, shadow) == expected, "shadow");
    let outline = |doc: &mut Document, card, _: &mut Fragment| {
        doc.update_resolved_style(card, |style| {
            style.outline_style = BorderStyle::Solid;
            style.outline_width = 5;
            style.outline_offset = 3;
            style.outline_color = StyleColor::Resolved(Color::from_rgba8(0, 120, 0, 255));
        });
    };
    let expected = turned_card(false, outline);
    assert_ne!(expected, plain);
    assert!(turned_card(true, outline) == expected, "outline");
}

#[test]
fn transforms_inside_a_turned_promoted_box_apply() {
    // A centred child with translate(-50%, -50%), and one thrown out of the box.
    for (place, transform) in [
        ((20, 20, 10, 10), moved(-5.0, -5.0)),
        ((15, 15, 10, 10), moved(0.0, -30.0)),
        ((5, 15, 20, 6), QUARTER),
    ] {
        let still = turned_card(false, |doc, card, fragment| {
            add_child(doc, card, fragment, place, Transform2D::IDENTITY);
        });
        let expected = turned_card(false, |doc, card, fragment| {
            add_child(doc, card, fragment, place, transform);
        });
        let promoted = turned_card(true, |doc, card, fragment| {
            add_child(doc, card, fragment, place, transform);
        });
        assert_ne!(expected, still);
        assert!(promoted == expected, "{place:?} {transform:?}");
    }
}

/// A box that layout moved out of a transformed ancestor takes that transform
/// with it, once.
#[test]
fn the_transform_of_a_removed_ancestor_applies_once() {
    let inside_moved = |doc: &mut Document, _: NodeId, fragment: &mut Fragment| {
        let ancestor = doc.create_node(ElementTag::Div);
        doc.append_child(doc.root(), ancestor);
        doc.update_resolved_style(ancestor, |style| style.transform = moved(17.0, 0.0));
        let reference = div_geometry::PhysicalRect::new(PhysicalOffset::zero(), fragment.size);
        fragment
            .promoted_transform_ancestors
            .push(div_layout::PromotedTransformAncestor {
                node_id: ancestor,
                source_offset: PhysicalOffset::zero(),
                source_size: fragment.size,
                visual_offset: PhysicalOffset::zero(),
                fragment_offset: PhysicalOffset::zero(),
                fragment_size: fragment.size,
                source_reference_box: reference,
                fragment_reference_box: reference,
                reference_block_size: None,
                reference_block_axis_is_x: false,
            });
    };
    let expected = turned_card(false, inside_moved);
    assert_ne!(expected, turned_card(false, |_, _, _| {}));
    assert!(turned_card(true, inside_moved) == expected);
}

#[test]
fn a_promoted_box_whose_ink_is_too_large_paints_directly() {
    let child = |factor: f32| {
        move |doc: &mut Document, card, fragment: &mut Fragment| {
            let grown = Transform2D {
                a: factor,
                d: factor,
                ..Transform2D::IDENTITY
            };
            add_child(doc, card, fragment, (0, 0, 40, 40), grown);
        }
    };
    let bounds = |factor: f32| {
        let mut doc = Document::new();
        let card = doc.create_node(ElementTag::Div);
        doc.append_child(doc.root(), card);
        let size = PhysicalSize::new(LayoutUnit::from_i32(40), LayoutUnit::from_i32(40));
        let mut fragment = Fragment::new_box(card, size);
        child(factor)(&mut doc, card, &mut fragment);
        promoted_ink_bounds(&doc, &fragment)
    };
    // 42 pixels with the room for rounding, 190 and 200 times as large.
    let below = bounds(190.0).expect("7,980 by 7,980 pixels fit");
    assert!(below.width() * below.height() <= PROMOTED_INK_PIXELS);
    assert_eq!(bounds(200.0), None);
    assert!(turned_card(true, child(1_000.0)) == turned_card(false, child(1_000.0)));
}

#[test]
fn a_promoted_box_without_effects_keeps_its_bitmap() {
    let mut doc = Document::new();
    let card = doc.create_node(ElementTag::Div);
    doc.append_child(doc.root(), card);
    let size = PhysicalSize::new(LayoutUnit::from_i32(40), LayoutUnit::from_i32(30));
    let mut fragment = Fragment::new_box(card, size);
    fragment.offset = PhysicalOffset::new(LayoutUnit::from_i32(7), LayoutUnit::from_i32(9));
    add_child(
        &mut doc,
        card,
        &mut fragment,
        (30, 5, 25, 10),
        Transform2D::IDENTITY,
    );
    assert_eq!(
        promoted_ink_bounds(&doc, &fragment),
        Some(promoted_transform_backing_bounds(&fragment))
    );
}
