//! Inspect first and moving frames separately from timing. The retained
//! check catches stale areas even where GPU and CPU coverage differ.
#[cfg(test)]
mod effects;
#[cfg(test)]
mod projected;
#[cfg(test)]
mod window;

use super::{App, Document, LogicalSize, SoftwareCompositor, ViewportMetrics};
use div_compositor::{picture_comparison::PictureDifference, VulkanOffscreen};

pub(super) fn compare<F: FnMut(&Document, u32)>(
    name: &str,
    size: (f64, f64),
    scale: f64,
    mount: impl FnOnce(&mut App) -> F,
) {
    let mut app = App::builder()
        .size(LogicalSize::new(size.0, size.1))
        .engine_options(crate::EngineOptions::default())
        .build()
        .unwrap();
    app.document()
        .set_viewport(ViewportMetrics::from_logical_size(size.0, size.1, scale).unwrap())
        .unwrap();
    let mut step = mount(&mut app);
    let document = app.document();
    let mut device =
        VulkanOffscreen::new(&std::env::var("DIV_TEST_VULKAN_DEVICE").unwrap_or_default()).unwrap();
    eprintln!("demo adapter {}", device.device_name());
    let mut first = None;
    let mut moved = false;
    for i in 0..=32 {
        step(document, i);
        document.begin_frame(f64::from(i) * 16.0).unwrap();
        let scene = document.with_engine_mut(|engine| engine.scene()).unwrap();
        if !matches!(i, 0 | 1 | 8 | 32) {
            device.draw_and_wait(&scene).unwrap();
            continue;
        }
        let frame = SoftwareCompositor::default().render(&scene).unwrap();
        let (area, retained) = device.render_damage_rgba(&scene).unwrap();
        let full = device.render_fresh_rgba(&scene).unwrap();
        let width = frame.width as usize;
        let vs_cpu = PictureDifference::measure(&frame.pixels, &retained, width);
        let vs_full = PictureDifference::measure(&full, &retained, width);
        eprintln!(
            "demo {name} scale={scale} frame={i} pixels={} replayed={area} vs_cpu={vs_cpu:?} vs_full={vs_full:?}",
            retained.len() / 4
        );
        assert_eq!(vs_full.changed, 0, "stale {name} at frame {i}");
        if let Some(initial) = &first {
            moved |= initial != &retained;
        } else {
            first = Some(retained);
        }
    }
    assert!(moved, "{name} had no visible change in the sampled frames");
}
