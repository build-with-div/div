//! Opt-in driver comparison. The regular executable has no Vulkan mode.
use super::{
    registry, SoftwareCompositor, TestBuilder, ViewportMetrics, LEGACY_HEIGHT, LEGACY_WIDTH,
};
use div_compositor::{picture_comparison::PictureDifference, VulkanOffscreen};
use std::collections::BTreeMap;

const COUNT: usize = 384;
type Fixture = (&'static str, TestBuilder);

fn sample() -> Vec<Fixture> {
    let mut all = registry();
    all.sort_by_key(|(id, _)| *id);
    let mut chosen = BTreeMap::new();
    // Keep the hand-written pages. Spread the remaining slots across the
    // registry, with extra representation for edge- and color-sensitive ink.
    for &(id, build) in &all {
        if id.starts_with("sp") || id.starts_with("pending/") {
            chosen.insert(id, build);
        }
    }
    for keyword in [
        "shadow",
        "radius",
        "gradient",
        "clip",
        "blend",
        "filter",
        "svg",
        "image",
        "canvas",
        "video",
        "scrollbar",
        "opacity",
        "mask",
        "transform",
    ] {
        let pool: Vec<_> = all
            .iter()
            .filter(|(id, _)| id.contains(keyword) && !chosen.contains_key(id))
            .copied()
            .collect();
        let n = pool.len().min(6);
        for i in 0..n {
            let (id, build) = pool[i * pool.len() / n];
            chosen.insert(id, build);
        }
    }
    all.retain(|(id, _)| !chosen.contains_key(id));
    let n = COUNT
        .checked_sub(chosen.len())
        .expect("increase sample to keep every focused case");
    assert!(all.len() >= n);
    for i in 0..n {
        let (id, build) = all[i * all.len() / n];
        chosen.insert(id, build);
    }
    assert_eq!(chosen.len(), COUNT);
    chosen.into_iter().collect()
}

#[test]
fn compare_vulkan_pages() {
    std::thread::Builder::new()
        .stack_size(64 << 20)
        .spawn(run)
        .unwrap()
        .join()
        .unwrap();
}

fn run() {
    div_paint::initialize_skia();
    let cases = sample();
    let mut gpu =
        VulkanOffscreen::new(&std::env::var("DIV_TEST_VULKAN_DEVICE").unwrap_or_default()).unwrap();
    eprintln!("page comparison on {}", gpu.device_name());
    for scale in [1.0, 1.5] {
        let viewport =
            ViewportMetrics::from_logical_size(LEGACY_WIDTH, LEGACY_HEIGHT, scale).unwrap();
        let mut exact = 0;
        let mut changed = 0;
        let mut absolute_sum = 0;
        let mut over_16 = 0;
        let mut outside = 0;
        let mut peak = [0u8; 4];
        for &(id, build) in &cases {
            let mut engine = build(viewport).unwrap_or_else(|e| panic!("{id} build: {e:?}"));
            let scene = engine
                .scene()
                .unwrap_or_else(|e| panic!("{id} scene: {e:?}"));
            let cpu = SoftwareCompositor::default()
                .render(&scene)
                .unwrap_or_else(|e| panic!("{id} CPU: {e:?}"));
            let pixels = gpu
                .render_fresh_rgba(&scene)
                .unwrap_or_else(|e| panic!("{id} Vulkan: {e}"));
            assert_eq!(
                cpu.viewport.physical_size(),
                viewport.physical_size(),
                "{id}"
            );
            let d = PictureDifference::measure(&cpu.pixels, &pixels, cpu.width as usize);
            if d.changed == 0 {
                exact += 1;
            } else {
                changed += d.changed;
                absolute_sum += d.absolute_sum;
                over_16 += d.over_16;
                outside += d.outside_neighborhood;
                for (max, value) in peak.iter_mut().zip(d.max_rgba) {
                    *max = (*max).max(value);
                }
            }
            eprintln!("page {id} scale={scale} {d:?}");
        }
        let total =
            COUNT * viewport.physical_width() as usize * viewport.physical_height() as usize;
        eprintln!("pages scale={scale} exact={exact}/{COUNT} changed={changed}/{total} sum={absolute_sum} max={peak:?} over_16={over_16} outside={outside}");
    }
}
