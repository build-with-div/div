//! Isolate perspective text from the card's edge and background paint.
use super::*;
use crate::Element;

// At 1.5x a glyph crosses the raster tile boundary at x=255. The
// measured peak was six levels. Alpha and retained replay stay exact.
const PROJECTED_TEXT_RGB_LIMIT: u8 = 6;

#[test]
fn compare_vulkan_projected_text() {
    let mut device =
        VulkanOffscreen::new(&std::env::var("DIV_TEST_VULKAN_DEVICE").unwrap_or_default()).unwrap();
    for scale in [1., 1.5] {
        let doc = Document::new(384, 224).unwrap();
        doc.set_viewport(ViewportMetrics::from_logical_size(384., 224., scale).unwrap())
            .unwrap();
        doc.body()
            .set_attribute("style", "margin:0;background:white")
            .unwrap();
        let label = Element::create(&doc, "div").unwrap();
        label.create_text_child("12 files available").unwrap();
        doc.body().append_child(&label).unwrap();
        for angle in [45, -30] {
            label.set_attribute("style",&format!(
                "position:absolute;left:80px;top:58px;width:192px;height:76px;padding:16px;\
                 font:15px/20px sans-serif;color:#123154;transform:perspective(100px) rotateY({angle}deg)"
            )).unwrap();
            let scene = doc.with_engine_mut(|engine| engine.scene()).unwrap();
            let cpu = SoftwareCompositor::default().render(&scene).unwrap();
            let (_, retained) = device.render_damage_rgba(&scene).unwrap();
            let gpu = device.render_fresh_rgba(&scene).unwrap();
            let damage = PictureDifference::measure(&gpu, &retained, cpu.width as usize);
            assert_eq!(damage.changed, 0, "stale projected label {damage:?}");
            let d = PictureDifference::measure(&cpu.pixels, &gpu, cpu.width as usize);
            eprintln!("projected angle={angle} scale={scale} {d:?}");
            assert!(
                // Perspective can cause viewport overflow. A gray scrollbar
                // by itself is not evidence that the blue label was painted.
                cpu.pixels.chunks_exact(4).any(|p| p[0] < p[2]),
                "blank label"
            );
            assert_eq!(d.max_rgba[3], 0);
            assert!(
                d.max_rgba[..3]
                    .iter()
                    .all(|&level| level <= PROJECTED_TEXT_RGB_LIMIT),
                "angle={angle} scale={scale} {d:?}"
            );
        }
    }
}
