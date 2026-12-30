//! The fallback glyph in mixed-1 from capture_panel_pixels.py. The first
//! glyph's advance determines the phase of the middle run.

use div_geometry::RasterConfiguration;
use div_style::{FontFamily, FontFamilyList};
use div_text::font::{Font, FontCollection, FontDescription, FontFaceDescriptor};
use div_text::shaping::{TextDirection, TextRasterPolicy, TextShaper};
use skia_safe::{
    surfaces, Color, ImageInfo, Paint, PixelGeometry, SurfaceProps, SurfacePropsFlags,
};
use std::sync::Arc;

const MASKS: &str =
    include_str!("../../../tests/fidelity/fixtures/popup-text-v1/fallback-linux.txt");
const GEIST: &[u8] =
    include_bytes!("../../../tests/fidelity/components/assets/fonts/geist/Geist-Variable.woff2");

fn strike(draw: impl FnOnce(&skia_safe::Canvas, &Paint)) -> (usize, usize, usize, Vec<u8>) {
    let props = SurfaceProps::new(SurfacePropsFlags::default(), PixelGeometry::RGBH);
    let info = ImageInfo::new_n32_premul((64, 40), None);
    let mut surface = surfaces::raster(&info, None, Some(&props)).unwrap();
    let canvas = surface.canvas();
    canvas.clear(Color::WHITE);
    let mut paint = Paint::default();
    paint
        .set_color(Color::from_rgb(17, 17, 17))
        .set_anti_alias(true);
    draw(canvas, &paint);
    let mut pixels = vec![0u8; 64 * 40 * 4];
    assert!(surface.read_pixels(&info, &mut pixels, 64 * 4, (0, 0)));
    let (mut left, mut top, mut right, mut bottom) = (64, 40, 0, 0);
    for (i, p) in pixels.chunks_exact(4).enumerate() {
        assert_eq!(&p[..3], &[p[0]; 3]);
        if p[0] != 255 {
            left = left.min(i % 64);
            top = top.min(i / 64);
            right = right.max(i % 64 + 1);
            bottom = bottom.max(i / 64 + 1);
        }
    }
    assert!(left < right);
    let mut mask = Vec::new();
    for y in top..bottom {
        mask.extend((left..right).map(|x| 255 - pixels[4 * (64 * y + x)]));
    }
    (left, right - left, bottom - top, mask)
}

#[test]
fn mixed_face_grey_mask() {
    let collection = FontCollection::system();
    collection
        .register(Arc::from(GEIST), FontFaceDescriptor::new("Geist"))
        .unwrap();
    let mut mismatches = vec![];
    assert_eq!(MASKS.lines().count(), 4);
    for line in MASKS.lines() {
        let mut fields = line.split_whitespace();
        let scale = fields.next().unwrap().parse::<f64>().unwrap();
        let mut value = || fields.next().unwrap().parse::<usize>().unwrap();
        let (x, w, h) = (value(), value(), value());
        let hex = fields.next().unwrap();
        assert_eq!(hex.len(), 2 * w * h);
        let mask: Vec<_> = (0..hex.len())
            .step_by(2)
            .map(|at| u8::from_str_radix(&hex[at..at + 2], 16).unwrap())
            .collect();
        let mut description = FontDescription::with_family_and_size(
            FontFamilyList::new([FontFamily::Named("Geist".to_owned())]).unwrap(),
            12. * scale as f32,
        );
        description.raster_configuration =
            RasterConfiguration::chromium_linux_lcd().at_display_scale(scale);
        let font = Font::new_in_collection(description, collection.clone());
        let shape = TextShaper::new().shape("A⌘B", &font, TextDirection::Ltr);
        let fallback = shape.sub_range(1, 2);
        let start = shape.width_for_range(0, 1);
        let blob = fallback
            .to_text_blob_on_layer(None, TextRasterPolicy::Skia, 1., None, false)
            .unwrap();
        let got = strike(|canvas, paint| {
            canvas.draw_text_blob(&blob, (start, 30.), paint);
        });
        // The reference measures Linux's installed fallback. On Windows
        // the face and scaler differ, but the run must still be grey.
        if cfg!(target_os = "linux") && got != (x, w, h, mask.clone()) {
            let data = &fallback.runs[0].font_data;
            let font = data.sk_font();
            eprintln!(
                "{scale}x {:?} {:?} {:?} origin {start}, got {:?} expected {:?}",
                data.source_info().origin(),
                data.typeface().family_name(),
                font.hinting(),
                (got.0, got.1, got.2),
                (x, w, h)
            );
            use skia_safe::FontHinting as H;
            for hint in [H::None, H::Slight, H::Normal, H::Full] {
                let mut f = font.clone();
                f.set_edging(skia_safe::font::Edging::AntiAlias)
                    .set_hinting(hint);
                for quarter in 0..4 {
                    let origin = start.floor() + quarter as f32 / 4.;
                    let other = strike(|canvas, paint| {
                        canvas.draw_str("⌘", (origin, 30.), &f, paint);
                    });
                    if other.3 == mask {
                        eprintln!("exact mask {hint:?} at {origin}, left {}", other.0);
                    }
                }
            }
            mismatches.push(scale);
        }
    }
    assert!(mismatches.is_empty(), "mismatched scales {mismatches:?}");
}
