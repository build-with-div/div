//! Opt-in offscreen drawing measurements. Use one process per scene and
//! renderer so the resident set never includes the other renderer's caches.
use crate::{App, Document, LogicalSize, ViewportMetrics};
use div_compositor::{SceneSnapshot, SoftwareCompositor};

enum Renderer {
    Processor(SoftwareCompositor),
    #[cfg(feature = "drawing-bench-vulkan")]
    Vulkan(div_compositor::VulkanOffscreen),
}

impl Renderer {
    fn draw(&mut self, scene: &SceneSnapshot) {
        match self {
            Self::Processor(cpu) => {
                std::hint::black_box(cpu.render(scene).unwrap());
            }
            #[cfg(feature = "drawing-bench-vulkan")]
            Self::Vulkan(device) => device.draw_and_wait(scene).unwrap(),
        }
    }
}
use std::time::Instant;

#[cfg(feature = "drawing-bench-vulkan")]
mod cost;
#[cfg(feature = "drawing-bench-vulkan")]
mod pictures;
#[cfg(test)]
mod style_changes;
#[cfg(windows)]
mod windows;

#[cfg(not(windows))]
fn sample() -> (f64, f64) {
    (f64::NAN, f64::NAN)
}
#[cfg(windows)]
use windows::sample;

fn median(mut values: [f64; 5]) -> f64 {
    values.sort_by(f64::total_cmp);
    values[2]
}

/// Time the same deterministic animation clock for each renderer.
pub fn run<F: FnMut(&Document, u32)>(
    name: &str,
    size: (f64, f64),
    mount: impl FnMut(&mut App) -> F,
) {
    #[cfg(feature = "drawing-bench-vulkan")]
    if std::env::var_os("DIV_DRAWING_COST").is_some() {
        return cost::measure(name, mount);
    }
    let mut mount = mount;
    #[cfg(feature = "drawing-bench-vulkan")]
    if let Ok(scale) = std::env::var("DIV_COMPARE_PICTURES") {
        return pictures::compare(name, size, scale.parse().unwrap(), mount);
    }
    let renderer = std::env::var("DIV_RENDERER").unwrap_or_else(|_| "processor".into());
    let scale = std::env::var("DIV_BENCH_SCALE").map_or(1.0, |s| s.parse::<f64>().unwrap());
    let start = Instant::now();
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
    let mut target = Renderer::Processor(SoftwareCompositor::default());
    let mut draw = |i: u32, target: &mut Renderer| {
        step(document, i);
        document.begin_frame(f64::from(i) * 16.0).unwrap();
        let scene = document.with_engine_mut(|engine| engine.scene()).unwrap();
        target.draw(&scene);
    };
    draw(0, &mut target);
    let first = start.elapsed().as_secs_f64() * 1e3;
    let create = Instant::now();
    match renderer.as_str() {
        #[cfg(feature = "drawing-bench-vulkan")]
        "vulkan" => {
            let device = div_compositor::VulkanOffscreen::new(
                &std::env::var("DIV_TEST_VULKAN_DEVICE").unwrap_or_default(),
            )
            .unwrap();
            eprintln!("adapter {}", device.device_name());
            target = Renderer::Vulkan(device);
        }
        "processor" => (),
        _ => panic!("choose processor or build drawing-bench-vulkan for Vulkan"),
    }
    let init = create.elapsed().as_secs_f64() * 1e3;
    for i in 1..=8 {
        draw(i, &mut target);
    }
    const FRAMES: u32 = 32;
    let mut wall = [0.; 5];
    let mut busy = [0.; 5];
    let mut rss = [0.; 5];
    for round in 0..5 {
        let before = sample().0;
        let clock = Instant::now();
        for i in 0..FRAMES {
            draw(9 + round as u32 * FRAMES + i, &mut target);
        }
        wall[round] = clock.elapsed().as_secs_f64() * 1e3 / f64::from(FRAMES);
        let (after, mem) = sample();
        busy[round] = (after - before) / f64::from(FRAMES);
        rss[round] = mem;
    }
    eprintln!("drawing {name} {renderer} {size:?} scale={scale} first_cpu_ms={first:.2} init_ms={init:.2} medians wall_ms={:.3} cpu_ms={:.3} rss_MiB={:.1} wall={wall:.2?} cpu={busy:.2?} rss={rss:.1?}",median(wall),median(busy),median(rss));
}
