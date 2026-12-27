//! Where a line in a registered font has its baseline, at every device
//! scale, against pinned Chromium 147 with the same files in `@font-face`
//! (`tests/fidelity/fixtures/web-font-baseline-v1`, written by
//! `tools/qualification/capture_web_font_baseline_oracle.py`).
#![cfg(target_os = "linux")]

use div::prelude::*;

const ORACLE: &str =
    include_str!("../../../tests/fidelity/fixtures/web-font-baseline-v1/chromium-linux.json");

#[test]
fn a_registered_fonts_baseline_is_a_web_fonts() {
    let oracle: serde_json::Value = serde_json::from_str(ORACLE).unwrap();
    let mut wrong = Vec::new();
    let mut seen = 0;
    for case in oracle["cases"].as_array().unwrap() {
        let text = |name: &str| case[name].as_str().unwrap().to_owned();
        let (family, size, line) = (text("family"), text("font_size"), text("line_height"));
        for (scale, expected) in case["device_px"].as_object().unwrap() {
            let scale: f64 = scale.parse().unwrap();
            let mut app = HeadlessApp::with_options(
                ViewportMetrics::from_logical_size(800.0, 600.0, scale).unwrap(),
                EngineOptions {
                    raster_configuration: RasterConfiguration::chromium_linux_lcd(),
                },
            )
            .unwrap();
            div_components::register_fonts(app.document()).unwrap();
            let style = format!("font-family: '{family}'; font-size: {size}; line-height: {line}");
            app.mount(move || {
                view! {
                    <div style={style}>
                        "Hxg"
                        <span style="display: inline-block; width: 1px; height: 1px"></span>
                    </div>
                }
            })
            .unwrap();
            app.document().update_all().unwrap();
            let block = app.document().body().first_child().unwrap().unwrap();
            let mark = block.first_child().unwrap().unwrap();
            let line_box = block.bounding_rect().unwrap().unwrap();
            let mark = mark.bounding_rect().unwrap().unwrap();
            let device = |value: f32| (f64::from(value) * scale * 100.0).round() / 100.0;
            let actual = [
                device(mark.y + mark.height - line_box.y),
                device(line_box.height),
            ];
            seen += 1;
            let expected: Vec<f64> = expected
                .as_array()
                .unwrap()
                .iter()
                .map(|value| value.as_f64().unwrap())
                .collect();
            if actual[..] != expected[..] {
                wrong.push(format!(
                    "{family} {size}/{line} at {scale}: Chromium {expected:?}, Div {actual:?}"
                ));
            }
        }
    }
    assert_eq!(seen, 21 * 4);
    assert!(wrong.is_empty(), "{wrong:#?}");
}
