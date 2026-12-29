//! Forced tracks without overflow have no thumbs. Exercise rounded masks
//! separately, including a vertical bar next to a projected label's position.
use super::*;

fn scrolling_scene(scale: f64, horizontal: bool) -> SceneSnapshot {
    let viewport = ViewportMetrics::from_logical_size(384., 224., scale).unwrap();
    let mut doc = Document::new();
    doc.set_raster_context(RasterConfiguration::chromium_linux_lcd(), scale);
    let root = doc.root();
    doc.update_resolved_style(root, |style| {
        style.overflow_x = Overflow::Auto;
        style.overflow_y = Overflow::Auto;
    });
    let child = doc.create_node(ElementTag::Div);
    doc.update_resolved_style(child, |style| {
        style.display = Display::Block;
        style.width = Length::px(if horizontal { 830. } else { 128. });
        style.height = Length::px(416.);
    });
    doc.append_child(root, child);
    let (fragment, picture) = div_paint::record_document(&doc, viewport).unwrap();
    let port = fragment.viewport_scrollport.unwrap();
    assert!(port.vertical_scrollbar && port.content_rect.height() > port.client_rect.height());
    assert_eq!(port.horizontal_scrollbar, horizontal);
    assert_eq!(
        port.content_rect.width() > port.client_rect.width(),
        horizontal
    );
    SceneSnapshot::new(SceneGeneration(1), picture, Arc::new(fragment), vec![])
}

#[test]
fn scrollable_viewport_strips_match_raster_coverage() {
    let mut compositor = Compositor::new(RasterDevice::default());
    for scale in [1., 1.5, 2.] {
        for horizontal in [false, true] {
            let scene = scrolling_scene(scale, horizontal);
            check(&mut compositor, &scene);
            assert_eq!(check(&mut compositor, &scene), None);
        }
    }
}

#[cfg(feature = "vulkan-comparison")]
#[test]
fn vulkan_scrollable_viewport_matches_processor() {
    let filter = std::env::var("DIV_TEST_VULKAN_DEVICE").unwrap_or_default();
    let mut gpu = VulkanOffscreen::new(&filter).unwrap();
    for scale in [1., 1.5, 2.] {
        for horizontal in [false, true] {
            let scene = scrolling_scene(scale, horizontal);
            let width = scene.viewport().physical_width() as usize;
            let cpu = reference(&scene);
            let pixels = gpu.render_fresh_rgba(&scene).unwrap();
            let direct = gpu.direct_control_sample(&scene).unwrap();
            let before = compare(&cpu, &direct, width);
            let after = compare(&cpu, &pixels, width);
            eprintln!(
                "thumb scale={scale} horizontal={horizontal} native={before:?} strips={after:?}"
            );
            assert_eq!(after, Difference::default());
        }
    }
}
