//! Text in a Mac's own fonts, compared with Chrome for Testing 147 on a Mac.
//!
//! `tests/fidelity/fixtures/mac-text-v1` has the heights and widths of lines,
//! text fields and the units `ex` and `ch` in 43 font families, and pictures of text for each value of
//! `-webkit-font-smoothing`. The fonts come with macOS, so a Mac with another
//! major version compares nothing and says so. PingFang is a font that macOS
//! downloads; a Mac without it compares the other families.
//! `tools/qualification/capture_mac_text_oracle.py` makes the recording.
#![cfg(target_os = "macos")]

#[path = "support/mac_fonts.rs"]
mod mac_fonts;

use std::path::{Path, PathBuf};
use std::process::Command;

use div::{Element, EngineOptions, HeadlessApp, RasterConfiguration, ViewportMetrics};
use serde_json::Value;

const PARTS: [&str; 11] = [
    "line height",
    "baseline",
    "text top",
    "text height",
    "text width",
    "input width",
    "input height",
    "textarea width",
    "textarea height",
    "ex",
    "ch",
];

fn fixture(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../tests/fidelity/fixtures/mac-text-v1")
        .join(name)
}

/// The recording, if its fonts are those of this Mac.
fn recording() -> Option<Value> {
    let record: Value =
        serde_json::from_slice(&std::fs::read(fixture("chromium.json")).unwrap()).unwrap();
    let version = Command::new("/usr/bin/sw_vers")
        .arg("-productVersion")
        .output()
        .unwrap();
    let here = String::from_utf8(version.stdout).unwrap();
    let recorded = record["macos"].as_str().unwrap();
    let major = |version: &str| version.trim().split('.').next().unwrap().to_owned();
    if major(&here) == major(recorded) {
        return Some(record);
    }
    eprintln!(
        "nothing compared: the recording is from macOS {recorded}, this is {}",
        here.trim()
    );
    None
}

fn app(width: f64, height: f64, scale: f64) -> HeadlessApp {
    HeadlessApp::with_options(
        ViewportMetrics::from_logical_size(width, height, scale).unwrap(),
        EngineOptions {
            raster_configuration: RasterConfiguration::chromium(),
        },
    )
    .unwrap()
}

fn append(parent: &Element, app: &HeadlessApp, tag: &str, style: &str) -> Element {
    let element = Element::create(app.document(), tag).unwrap();
    element.set_attribute("style", style).unwrap();
    parent.append_child(&element).unwrap();
    element
}

#[test]
fn lines_and_fields_are_as_large_as_in_chromium() {
    let Some(record) = recording() else { return };
    let app = app(800.0, 600.0, 1.0);
    let body = app.document().body();
    body.set_attribute("style", "margin:0").unwrap();
    let mut fonts = record["metrics"].as_object().unwrap().clone();
    if !mac_fonts::has_recorded_ping_fang() {
        let all = fonts.len();
        fonts.retain(|font, _| !font.contains("'PingFang SC'"));
        let left_out = all - fonts.len();
        eprintln!("{left_out} of {all} not compared: this Mac has another PingFang");
    }
    let bare = "display:block;padding:0;border:0;overflow:hidden";
    let groups: Vec<[Element; 7]> = (fonts.keys())
        .map(|font| {
            let line = append(&body, &app, "div", &format!("font:{font}"));
            let text = append(&line, &app, "span", "");
            text.set_text("0x Hamburg").unwrap();
            let mark = append(&line, &app, "b", "display:inline-block;width:1px;height:0");
            let style = format!("{bare};font:{font}");
            let input = append(&body, &app, "input", &style);
            input.set_attribute("size", "20").unwrap();
            let area = append(&body, &app, "textarea", &style);
            area.set_attribute("cols", "20").unwrap();
            area.set_attribute("rows", "2").unwrap();
            let units = append(&body, &app, "div", &format!("font:{font}"));
            let [ex, ch] =
                ["ex", "ch"].map(|unit| append(&units, &app, "div", &format!("width:100{unit}")));
            [line, text, mark, input, area, ex, ch]
        })
        .collect();
    app.document().update_all().unwrap();

    let mut wrong = Vec::new();
    for ((font, chromium), group) in fonts.iter().zip(&groups) {
        let [line, text, mark, input, area, ex, ch] =
            (group.each_ref()).map(|element| element.bounding_rect().unwrap().unwrap());
        let found = [
            line.height,
            mark.y - line.y,
            text.y - line.y,
            text.height,
            text.width,
            input.width,
            input.height,
            area.width,
            area.height,
            ex.width,
            ch.width,
        ];
        for (index, part) in PARTS.iter().enumerate() {
            let expected = chromium[index].as_f64().unwrap();
            if (expected - f64::from(found[index])).abs() <= 0.02 {
                continue;
            }
            wrong.push(format!(
                "{font}: {part}: Chromium {expected}, Div {}",
                found[index]
            ));
        }
    }
    assert!(wrong.is_empty(), "{} differ: {wrong:#?}", wrong.len());
}

fn decode(bytes: &[u8]) -> (u32, u32, Vec<[u8; 3]>) {
    let mut decoder = png::Decoder::new(std::io::Cursor::new(bytes));
    decoder.set_transformations(png::Transformations::EXPAND);
    let mut reader = decoder.read_info().unwrap();
    let mut pixels = vec![0; reader.output_buffer_size().unwrap()];
    let info = reader.next_frame(&mut pixels).unwrap();
    let samples = info.color_type.samples();
    let pixels = (pixels[..info.buffer_size()].chunks_exact(samples))
        .map(|pixel| [pixel[0], pixel[1 % samples], pixel[2 % samples]])
        .collect();
    (info.width, info.height, pixels)
}

#[test]
fn text_has_the_pixels_of_chromium() {
    let Some(record) = recording() else { return };
    let text = record["text"].as_str().unwrap();
    let mut wrong = Vec::new();
    for smoothing in ["auto", "antialiased", "none", "subpixel-antialiased"] {
        for scale in [1, 2] {
            let picture = match smoothing {
                "subpixel-antialiased" => "auto",
                other => other,
            };
            let recorded = std::fs::read(fixture(&format!("{picture}-{scale}x.png"))).unwrap();
            let (width, height, expected) = decode(&recorded);
            let app = app(
                f64::from(width / scale),
                f64::from(height / scale),
                f64::from(scale),
            );
            let body = app.document().body();
            let style =
                format!("margin:0;background-color:#fff;-webkit-font-smoothing:{smoothing}");
            body.set_attribute("style", &style).unwrap();
            for line in record["lines"].as_array().unwrap() {
                let line = append(&body, &app, "div", line.as_str().unwrap());
                line.set_text(text).unwrap();
            }
            let drawn = app.render_png_at(0.0).unwrap();
            let (found_width, found_height, found) = decode(&drawn);
            assert_eq!((found_width, found_height), (width, height));
            let differ: Vec<_> = (expected.iter().zip(&found).enumerate())
                .filter(|(_, (chromium, div))| chromium != div)
                .map(|(at, pair)| (at as u32 % width, at as u32 / width, pair))
                .collect();
            if let Some(first) = differ.first() {
                let count = differ.len();
                wrong.push(format!("{smoothing} {scale}x: {count} pixels, {first:?}"));
            }
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}
