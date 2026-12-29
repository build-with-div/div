//! Read the premultiplied BGRA samples used by the paint fixtures.
//! N32 is RGBA on Apple silicon. Never infer channel order from endianness.
use skia_safe::{ColorType, Surface};

pub(crate) fn bgra(surface: &mut Surface) -> Vec<u8> {
    let info = surface.image_info().with_color_type(ColorType::BGRA8888);
    let mut bytes = vec![0; info.compute_min_byte_size()];
    assert!(surface.read_pixels(&info, &mut bytes, info.min_row_bytes(), (0, 0)));
    bytes
}

#[test]
fn capture_order_is_independent_of_the_render_target() {
    use skia_safe::{surfaces, AlphaType, Color, ImageInfo};
    for order in [ColorType::RGBA8888, ColorType::BGRA8888] {
        let info = ImageInfo::new((2, 1), order, AlphaType::Premul, None);
        let mut surface = surfaces::raster(&info, None, None).unwrap();
        surface.canvas().clear(Color::from_rgb(211, 67, 33));
        assert_eq!(bgra(&mut surface), [33, 67, 211, 255].repeat(2));
    }
}
