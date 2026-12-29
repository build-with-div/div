//! Exercise the actual engine's device-pixel recordings. Direct paint
//! samples use CSS-pixel recordings scaled by the compositor instead.
use super::*;
use crate::Element;

fn device() -> VulkanOffscreen {
    VulkanOffscreen::new(&std::env::var("DIV_TEST_VULKAN_DEVICE").unwrap_or_default()).unwrap()
}

#[test]
fn compare_vulkan_caret() {
    let document = Document::new(1920, 1080).unwrap();
    let input = Element::create(&document, "input").unwrap();
    input
        .set_attribute("style", "width: 240px; color: red; outline: none")
        .unwrap();
    document.body().append_child(&input).unwrap();
    input.focus().unwrap();
    let scene = || document.with_engine_mut(|engine| engine.scene()).unwrap();
    let mut gpu = device();
    let initial = gpu.render_fresh_rgba(&scene()).unwrap();
    for visible in [false, true] {
        assert!(document
            .with_engine_mut(|engine| Ok(engine.set_caret_visible(visible)))
            .unwrap());
        let current = scene();
        let (area, pixels) = gpu.render_damage_rgba(&current).unwrap();
        eprintln!("caret visible={visible} replayed={area}/2073600");
        assert!((1..1920 * 1080).contains(&area));
        assert_eq!(pixels == initial, visible);
        let full = gpu.render_fresh_rgba(&current).unwrap();
        assert!(pixels == full, "stale caret pixels");
        let (idle, repeated) = gpu.render_damage_rgba(&scene()).unwrap();
        assert_eq!(idle, 0);
        assert!(pixels == repeated);
    }
}

#[test]
fn compare_vulkan_scrollbars() {
    let mut gpu = device();
    for scale in [1., 1.25, 1.5, 1.75] {
        let document = Document::new(600, 151).unwrap();
        document
            .set_viewport(ViewportMetrics::from_logical_size(600., 151., scale).unwrap())
            .unwrap();
        document
            .document_element()
            .set_attribute("style", "overflow: scroll")
            .unwrap();
        let scene = document.with_engine_mut(|engine| engine.scene()).unwrap();
        let port = scene.fragments().viewport_scrollport.unwrap();
        assert!(port.horizontal_scrollbar && port.vertical_scrollbar);
        let cpu = SoftwareCompositor::default().render(&scene).unwrap();
        let pixels = gpu.render_fresh_rgba(&scene).unwrap();
        let delta = PictureDifference::measure(&cpu.pixels, &pixels, cpu.width as usize);
        eprintln!("engine scrollbars scale={scale} {delta:?}");
        assert_eq!(delta.changed, 0);
    }
}
