//! Same recording, two renderers. Time scene construction separately.
use super::*;
use div_compositor::VulkanOffscreen;

fn us(start: Instant) -> u64 {
    start.elapsed().as_micros() as u64
}

pub(super) fn measure<F: FnMut(&Document, u32)>(name: &str, mut mount: impl FnMut(&mut App) -> F) {
    let mut gpu = VulkanOffscreen::new("").unwrap();
    for (width, height) in [(1000, 800), (2560, 1440)] {
        for scale in [1., 2.] {
            let size = LogicalSize::new(width as f64, height as f64);
            let mut app = App::builder()
                .size(size)
                .engine_options(crate::EngineOptions::default())
                .build()
                .unwrap();
            app.document()
                .set_viewport(
                    ViewportMetrics::from_logical_size(width as f64, height as f64, scale).unwrap(),
                )
                .unwrap();
            let mut step = mount(&mut app);
            let doc = app.document();
            let mut cpu = SoftwareCompositor::default();
            let mut samples = Vec::new();
            let mut raster = Vec::new();
            for i in 0..=if name == "hover" { 10 } else { 32 } {
                let now = Instant::now();
                step(doc, i);
                if name == "caret" && i > 0 {
                    doc.with_engine_mut(|engine| Ok(engine.set_caret_visible(i % 2 == 0)))
                        .unwrap();
                }
                doc.begin_frame(f64::from(i) * 16.).unwrap();
                let update = us(now);
                let start = Instant::now();
                let scene = doc.with_engine_mut(|engine| engine.scene()).unwrap();
                let record = us(start);
                let start = Instant::now();
                let frame = cpu.render(&scene).unwrap();
                let draw = us(start);
                let pixels = u64::from(frame.width) * u64::from(frame.height);
                let changed = cpu.last_render_damage().map_or(pixels, |r| {
                    r.iter()
                        .map(|d| u64::from(d.width) * u64::from(d.height))
                        .sum()
                });
                let start = Instant::now();
                gpu.draw_and_wait(&scene).unwrap();
                let vk = us(start);
                if i != 0 {
                    samples.push([update, record, draw, vk, changed * 1000 / pixels]);
                    raster.push((draw, changed * 1000 / pixels));
                }
            }
            let mid: [u64; 5] = std::array::from_fn(|j| {
                samples.sort_by_key(|s| s[j]);
                samples[samples.len() / 2][j]
            });
            eprintln!("cost {name} {width}x{height}@{scale} update_record_cpu_vk_us_damage_permille={mid:?} raw={raster:?}");
        }
    }
}
