//! Exercise both native byte orders on any host, including a partial draw.
use super::*;
use skia_safe::{surfaces, AlphaType, Color, ColorType, Data, IRect, Image, ImageInfo};

#[test]
fn presentation_and_png_preserve_red_and_blue_on_both_targets() {
    let viewport = ViewportMetrics::from_logical_size(2., 1., 1.).unwrap();
    let scene = recorded_scene(viewport, RasterConfiguration::default());
    for order in [ColorType::RGBA8888, ColorType::BGRA8888] {
        let info = ImageInfo::new((2, 1), order, AlphaType::Premul, None);
        let mut surface = surfaces::raster(&info, None, None).unwrap();
        surface.canvas().clear(Color::RED);
        let frame = frame_from_surface(&scene, &mut surface).unwrap();
        assert_eq!(&frame.pixels[..], &[255, 0, 0, 255, 255, 0, 0, 255]);
        surface
            .canvas()
            .clip_irect(IRect::from_xywh(1, 0, 1, 1), skia_safe::ClipOp::Intersect);
        surface.canvas().clear(Color::BLUE);
        let frame = frame_from_surface(&scene, &mut surface).unwrap();
        let expected = [255, 0, 0, 255, 0, 0, 255, 255];
        assert_eq!(&frame.pixels[..], &expected);
        let png = encode_png(&frame.pixels, 2, 1, frame.stride).unwrap();
        let image = Image::from_encoded(Data::new_copy(&png)).unwrap();
        let mut rgba = [0u8; 8];
        assert!(image.read_pixels(
            &info.with_color_type(ColorType::RGBA8888),
            &mut rgba,
            8,
            (0, 0),
            skia_safe::image::CachingHint::Disallow
        ));
        assert_eq!(rgba, expected);
    }
}
