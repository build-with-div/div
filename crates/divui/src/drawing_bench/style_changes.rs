//! Change one declaration at a time on a live document. Include overlapping
//! text, an icon and two background colors so that masks, blending, filters
//! and damage all have visible effects. Read only Div's CSS inputs.
use super::*;
use crate::Element;
use std::collections::HashSet;
use std::hash::{DefaultHasher, Hash, Hasher};

const PROPERTIES: &[&str] = &[
    "font",
    "font-size",
    "font-weight",
    "letter-spacing",
    "word-spacing",
    "line-height",
    "text-decoration",
    "text-transform",
    "text-shadow",
    "color",
    "background-color",
    "background-image",
    "background",
    "box-shadow",
    "border-radius",
    "border-top-left-radius",
    "opacity",
    "clip-path",
    "mask-image",
    "filter",
    "backdrop-filter",
    "mix-blend-mode",
    "rotate",
    "translate",
    "scale",
    "transform",
];

fn visit(scale: f64, mut inspect: impl FnMut(&str, usize, &SceneSnapshot, &[u8], usize)) {
    let data = std::fs::read_to_string("../../tests/fidelity/fixtures/everyday-css-v1/cases.json")
        .unwrap();
    let inputs: serde_json::Value = serde_json::from_str(&data).unwrap();
    let doc = Document::new(384, 224).unwrap();
    doc.set_viewport(ViewportMetrics::from_logical_size(384., 224., scale).unwrap())
        .unwrap();
    let body = doc.body();
    body.set_attribute(
        "style",
        "margin:0;background:#edf3fa;font:20px/28px sans-serif",
    )
    .unwrap();
    let add = |parent: &Element, style: &str| {
        let item = Element::create(&doc, "div").unwrap();
        item.set_attribute("style", style).unwrap();
        parent.append_child(&item).unwrap();
        item
    };
    add(
        &body,
        "position:absolute;inset:0 55% 0 0;background:#20558c",
    );
    let card = add(&body, "");
    add(
        &card,
        "float:left;width:14px;height:14px;margin:7px;border-radius:50%;background:#ea732d",
    );
    card.create_text_child("Library").unwrap();
    add(&card, "font-size:75%;line-height:1.3")
        .create_text_child("12 files available")
        .unwrap();
    let base = "position:absolute;left:80px;top:58px;width:192px;height:76px;padding:14px;\
                background:#ffffffce;border:2px solid currentcolor;border-radius:12px;color:#123154";
    let mut fingerprints = HashSet::new();
    let mut total = 0;
    for &property in PROPERTIES {
        let values = inputs["properties"][property].as_array().unwrap();
        for (index, value) in values.iter().enumerate() {
            let value = value.as_str().unwrap();
            if value.contains("url(") {
                continue;
            }
            card.set_attribute("style", &format!("{base};{property}:{value}"))
                .unwrap();
            let scene = doc.with_engine_mut(|engine| engine.scene()).unwrap();
            let cpu = SoftwareCompositor::default().render(&scene).unwrap();
            // Invalid declarations and equivalent spellings can render the
            // same picture. Count them separately from distinct images.
            let mut hash = DefaultHasher::new();
            cpu.pixels.hash(&mut hash);
            fingerprints.insert(hash.finish());
            total += 1;
            inspect(property, index, &scene, &cpu.pixels, cpu.width as usize);
        }
    }
    eprintln!(
        "styles scale={scale} inputs={total} distinct_cpu={}",
        fingerprints.len()
    );
    assert!(total >= 300);
    assert!(
        fingerprints.len() >= 100,
        "too few distinct styles took effect"
    );
}

#[test]
fn style_changes_produce_distinct_recordings() {
    for scale in [1., 1.5] {
        visit(scale, |_, _, _, _, _| {});
    }
}

#[cfg(feature = "drawing-bench-vulkan")]
#[test]
fn compare_vulkan_style_changes() {
    use div_compositor::{picture_comparison::PictureDifference, VulkanOffscreen};
    let mut device =
        VulkanOffscreen::new(&std::env::var("DIV_TEST_VULKAN_DEVICE").unwrap_or_default()).unwrap();
    eprintln!("styles adapter {}", device.device_name());
    let mut failures = 0;
    for scale in [1., 1.5] {
        let mut first = true;
        let (mut changed, mut sum, mut peak, mut outside, mut exact, mut stale) =
            (0usize, 0u64, 0u8, 0usize, 0usize, 0usize);
        visit(scale, |property, index, scene, cpu, width| {
            // The independent redraw becomes the known-good retained image
            // for the next transition. Never mix two document histories.
            let retained = (!first).then(|| device.render_damage_rgba(scene).unwrap());
            first = false;
            let full = device.render_fresh_rgba(scene).unwrap();
            if let Some((area, retained)) = retained {
                let damage = PictureDifference::measure(&full, &retained, width);
                if damage.changed != 0 {
                    stale += 1;
                    eprintln!(
                        "retained {property}[{index}] scale={scale} replayed={area} {damage:?}"
                    );
                }
            }
            let d = PictureDifference::measure(cpu, &full, width);
            changed += d.changed;
            sum += d.absolute_sum;
            peak = peak.max(*d.max_rgba.iter().max().unwrap());
            outside += d.outside_neighborhood;
            exact += usize::from(d.changed == 0);
            eprintln!("style {property}[{index}] scale={scale} {d:?}");
            // Extra diagnostics for large jumps. Every difference still
            // counts, including one-level differences on a single pixel.
            if d.max_rgba.iter().any(|&delta| delta >= 128) {
                div_compositor::picture_comparison::edges::report(cpu, &full, width);
            }
        });
        eprintln!("styles scale={scale} exact={exact} changed={changed} sum={sum} peak={peak} outside={outside} stale={stale}");
        failures += stale;
    }
    assert_eq!(failures, 0, "retained drawing differed from full replay");
}
