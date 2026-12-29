//! Layer text smoothing against the pinned Linux capture. Both lines are
//! neutral, so only LCD coverage can make the channels differ.

use div::typed_style::stylesheet::StyleSheet;
use div::{
    Document, Element, EngineOptions, FontFaceDescriptor, RasterConfiguration, ViewportMetrics,
};
use serde_json::Value;

const DATA: &str =
    include_str!("../../../tests/fidelity/fixtures/popup-text-v1/chromium-linux.json");
const GEIST: &[u8] =
    include_bytes!("../../../tests/fidelity/components/assets/fonts/geist/Geist-Variable.woff2");

fn add(document: &Document, parent: &Element, tag: &str, id: &str, css: &str) -> Element {
    let e = Element::create(document, tag).unwrap();
    if !id.is_empty() {
        e.set_attribute("id", id).unwrap();
    }
    if !css.is_empty() {
        e.set_attribute("style", css).unwrap();
    }
    parent.append_child(&e).unwrap();
    e
}

fn page(data: &Value, row: &Value, scale: f64, text: &str) -> Document {
    let width = data["viewport"][0].as_f64().unwrap();
    let height = data["viewport"][1].as_f64().unwrap();
    let doc = Document::with_options(
        ViewportMetrics::from_logical_size(width, height, scale).unwrap(),
        EngineOptions {
            raster_configuration: RasterConfiguration::chromium_linux_lcd(),
        },
    )
    .unwrap();
    doc.register_font_face(GEIST, FontFaceDescriptor::new("Geist"))
        .unwrap();
    let (sheet, report) = StyleSheet::from_css(data["css"].as_str().unwrap());
    assert!(report.is_empty(), "{report:?}");
    doc.adopt_stylesheet(&sheet).unwrap();
    let body = doc.body();
    add(&doc, &body, "div", "control", "")
        .set_text(text)
        .unwrap();
    let setup = row["setup"].as_str().unwrap();
    let parent = if setup == "containing-block" {
        add(&doc, &body, "div", "", "transform:translateX(4px)")
    } else {
        body.clone()
    };
    let tag = if setup == "dialog" { "dialog" } else { "div" };
    let mut css = row["outer"].as_str().unwrap().to_owned();
    if let Some(name) = row["animation"].as_str().filter(|name| !name.is_empty()) {
        let fill = row["fill"].as_str().unwrap();
        css.push_str(&format!("animation:{name} 120s linear -60s {fill}"));
    }
    let panel = add(&doc, &parent, tag, "box", &css);
    let child = add(&doc, &panel, "div", "child", row["child"].as_str().unwrap());
    let line = add(&doc, &child, "div", "line", "");
    if setup == "input" {
        let input = add(&doc, &line, "input", "", "");
        input.set_control_value(text).unwrap();
        input.set_attribute("disabled", "").unwrap();
    } else {
        line.set_text(text).unwrap();
    }
    match setup {
        "" | "input" | "containing-block" => {}
        "dialog" => panel.show_modal().unwrap(),
        "popover" => {
            panel.set_attribute("popover", "manual").unwrap();
            panel.show_popover(None).unwrap();
        }
        "overflow" => {
            add(&doc, &child, "div", "", "height:128px");
        }
        "long-page" => {
            add(&doc, &body, "div", "", "height:500px");
        }
        "filter-sibling" | "fixed-filter-sibling" => {
            let position = if setup.starts_with("fixed") {
                "fixed"
            } else {
                "absolute"
            };
            let css = format!(
                "position:{position};left:8px;top:12px;width:16px;height:16px;\
                background:black;filter:blur(1px);box-shadow:0 4px 8px -2px rgb(0 0 0 / 20%)"
            );
            add(&doc, &body, "div", "", &css);
        }
        other => panic!("unknown page setup {other}"),
    }
    doc.begin_frame(0.0).unwrap();
    doc
}

fn smoothing(bitmap: &div::Bitmap, line: &Value) -> &'static str {
    let edge = |i: usize| line["device_rect"][i].as_u64().unwrap() as usize;
    let mut first = None;
    let mut varies = false;
    for y in edge(1)..edge(3) {
        let row = &bitmap.pixels()[y * bitmap.stride()..];
        for p in row[edge(0) * 4..edge(2) * 4].chunks_exact(4) {
            if p[0] != p[1] || p[1] != p[2] {
                return "lcd";
            }
            varies |= *first.get_or_insert(p[0]) != p[0];
        }
    }
    if varies {
        "grey"
    } else {
        "no-ink"
    }
}

// In these frames every glyph sits over flat white. Compare the measured
// ink as well as its kind, since a desaturated LCD mask can also look grey.
// Windows uses a different font rasterizer from the Linux capture.
#[cfg(target_os = "linux")]
#[test]
fn fixed_text_has_chromes_ink_coverage() {
    let data: Value = serde_json::from_str(DATA).unwrap();
    let mut failures = Vec::new();
    let mut count = 0;
    for row in data["cases"].as_array().unwrap() {
        if !matches!(
            row["name"].as_str().unwrap(),
            "fixed-solid" | "fixed-clear" | "fixed-shadow"
        ) {
            continue;
        }
        for (scale, frames) in row["samples"].as_object().unwrap() {
            let frame = &data["frames"][frames["static"].as_u64().unwrap() as usize];
            let doc = page(
                &data,
                row,
                scale.parse().unwrap(),
                data["lines"][0]["text"].as_str().unwrap(),
            );
            let bitmap = doc.render_to_bitmap().unwrap();
            for index in frame["lines"].as_array().unwrap() {
                let line = &data["lines"][index.as_u64().unwrap() as usize];
                let edge = |i: usize| line["device_rect"][i].as_u64().unwrap() as usize;
                let mut ink = 0;
                let mut coloured = 0;
                for y in edge(1)..edge(3) {
                    let pixels = &bitmap.pixels()[y * bitmap.stride()..];
                    for p in pixels[edge(0) * 4..edge(2) * 4].chunks_exact(4) {
                        ink += u64::from(p[..3] != [255; 3]);
                        coloured += u64::from(p[0] != p[1] || p[1] != p[2]);
                    }
                }
                let expected = (
                    line["ink"].as_u64().unwrap(),
                    line["coloured"].as_u64().unwrap(),
                );
                if (ink, coloured) != expected {
                    failures.push(format!(
                        "{} {scale}x {}: ({ink}, {coloured}), expected {expected:?}",
                        row["name"], line["role"]
                    ));
                }
                count += 1;
            }
        }
    }
    assert_eq!(count, 24);
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

#[test]
fn page_and_layer_text_match_chrome_during_and_after_motion() {
    check_samples(DATA, 1080);
}

#[test]
fn panel_translation_preserves_the_layer_baseline() {
    let data: Value = serde_json::from_str(DATA).unwrap();
    let render = |placement: &str| {
        let case = serde_json::json!({
            "outer": format!("position:fixed;box-shadow:0 1px transparent;{placement}"),
            "setup": "", "child": "",
        });
        page(&data, &case, 1., "Baseline")
            .render_to_bitmap()
            .unwrap()
            .pixels()
            .to_vec()
    };
    let previous = render("top:72px");
    let next = render("top:73px");
    assert!(previous != next);
    assert!(render("top:72.5px;translate:0 -0.25px") == next);
    assert!(render("top:72.25px;translate:0 0.375px") == previous);
}

#[test]
fn partial_backgrounds_and_nested_layers_match_chrome() {
    check_samples(
        include_str!("../../../tests/fidelity/fixtures/popup-text-v1/coverage-linux.json"),
        264,
    );
}

fn check_samples(input: &str, expected_lines: usize) {
    let data: Value = serde_json::from_str(input).unwrap();
    let mut failures = Vec::new();
    let mut count = 0;
    for row in data["cases"].as_array().unwrap() {
        for (scale, frames) in row["samples"].as_object().unwrap() {
            let doc = page(
                &data,
                row,
                scale.parse().unwrap(),
                data["lines"][0]["text"].as_str().unwrap(),
            );
            for (phase, time) in [("static", 0.0), ("running", 100.0), ("ended", 61_000.0)] {
                let Some(frame) = frames[phase].as_u64() else {
                    continue;
                };
                doc.begin_frame(time).unwrap();
                let bitmap = doc.render_to_bitmap().unwrap();
                if phase == "ended" {
                    let fresh = doc.render_fresh_to_bitmap().unwrap();
                    assert!(
                        bitmap.pixels() == fresh.pixels(),
                        "{} at {scale}x",
                        row["name"]
                    );
                }
                for index in data["frames"][frame as usize]["lines"].as_array().unwrap() {
                    let line = &data["lines"][index.as_u64().unwrap() as usize];
                    let got = smoothing(&bitmap, line);
                    let expected = line["smoothing"].as_str().unwrap();
                    // The same glyphs have grey coverage under CoreText,
                    // including opaque layers eligible for LCD elsewhere.
                    let expected = match expected {
                        "lcd" if cfg!(target_os = "macos") => "grey",
                        other => other,
                    };
                    if got != expected {
                        failures.push(format!(
                            "{} {phase} {scale}x {}: {got}, expected {expected}",
                            row["name"], line["role"]
                        ));
                    }
                    count += 1;
                }
            }
        }
    }
    assert_eq!(count, expected_lines);
    assert!(
        failures.is_empty(),
        "{} of {count} differ\n{}",
        failures.len(),
        failures.join("\n")
    );
}
