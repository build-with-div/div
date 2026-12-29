//! Reuse only Div's CSS inputs. No browser pictures or gap lists are read.
mod sampling;
use super::*;
use crate::Element;
use serde_json::Value;

fn populate(document: &Document, parent: &Element, children: &Value) {
    for node in children.as_array().unwrap() {
        let item = Element::create(document, "div").unwrap();
        item.set_attribute("style", node[0].as_str().unwrap())
            .unwrap();
        parent.append_child(&item).unwrap();
        populate(document, &item, &node[1]);
    }
}

#[test]
fn compare_vulkan_effects() {
    let text =
        std::fs::read_to_string("../../tests/fidelity/fixtures/everyday-css-paint-v1/cases.json")
            .unwrap();
    let cases: Value = serde_json::from_str(&text).unwrap();
    let cases = cases.as_object().unwrap();
    assert!(!cases.is_empty());
    let mut gpu =
        VulkanOffscreen::new(&std::env::var("DIV_TEST_VULKAN_DEVICE").unwrap_or_default()).unwrap();
    eprintln!("effects adapter {}", gpu.device_name());
    for scale in [1.0, 1.5] {
        let mut exact = 0;
        let mut changed = 0;
        let mut outside = 0;
        let mut peak = 0;
        let mut sum = 0;
        for (name, tree) in cases {
            let document = Document::new(640, 360).unwrap();
            document
                .set_viewport(ViewportMetrics::from_logical_size(640., 360., scale).unwrap())
                .unwrap();
            document
                .document_element()
                .set_attribute("style", "background: white")
                .unwrap();
            let body = document.body();
            body.set_attribute("style", "margin: 0").unwrap();
            populate(&document, &body, tree);
            let scene = document.with_engine_mut(|engine| engine.scene()).unwrap();
            let cpu = SoftwareCompositor::default().render(&scene).unwrap();
            let pixels = gpu.render_fresh_rgba(&scene).unwrap();
            let d = PictureDifference::measure(&cpu.pixels, &pixels, cpu.width as usize);
            sampling::check(name, scale, &d);
            if d.changed == 0 {
                exact += 1;
            } else {
                changed += d.changed;
                sum += d.absolute_sum;
                outside += d.outside_neighborhood;
                peak = peak.max(*d.max_rgba.iter().max().unwrap());
                eprintln!("effect {name} scale={scale} {d:?}");
            }
        }
        eprintln!("effects scale={scale} exact={exact}/{} changed={changed} sum={sum} peak={peak} outside={outside}",cases.len());
    }
}
