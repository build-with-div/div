//! What an outer `svg` clips, compared with pinned Chromium (Linux) at three
//! device scales: the pixels, and what a pointer hits.
//!
//! The cases are `svg-viewport-v1/cases.json`; the pictures are Chromium's
//! (`tools/qualification/capture_svg_embedded_oracle.py --fixtures
//! svg-viewport-v1`). They hold no text. `PIXEL_OUT=DIR` writes Div's pictures
//! there.

use div::{
    Document, Element, EngineOptions, HeadlessApp, Namespace, RasterConfiguration, ViewportMetrics,
};
use div_style::stylesheet::StyleSheet;
use serde_json::{json, Value};
use std::path::PathBuf;

const SCALES: [&str; 3] = ["1", "1.25", "2"];

/// What differs in pixels: case, scale, count.
const PIXEL_GAPS: &[(&str, &str, usize)] = &[
    // The edges of a turned clip, at most 32 levels.
    ("scaled", "1", 290),
    // The corners of a rounded clip between pixels.
    ("radius-edges", "1.25", 38),
    ("radius-edges-content", "1.25", 38),
    ("radius-edges-margin", "1.25", 81),
    ("radius-margin", "1.25", 46),
    ("scaled", "1.25", 299),
    ("scaled", "2", 474),
];

/// Where a pointer hits something else: the start of each message.
const HIT_GAPS: &[&str] = &[
    // Div doesn't round the corners of a box for hits.
    "inline-block-child at y=35",
    "inline-block-child at y=55",
    // A point on the last edge of a shape in a nested `svg`.
    "inner-clip-y at y=95",
    "paint-radius at y=35",
    "paint-radius at y=65",
    "radius at y=35",
    "radius at y=65",
    "radius-clip-x at y=35",
    "radius-clip-x at y=65",
    "radius-margin at y=35",
    // Chromium hits the content one pixel left of the rounded box, but nothing
    // more of what the margin leaves to see.
    "radius-margin at y=45",
    "radius-margin at y=55",
    "radius-margin at y=65",
];

fn fixture(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../tests/fidelity/fixtures/svg-viewport-v1")
        .join(name)
}

fn read_json(name: &str) -> Value {
    serde_json::from_slice(&std::fs::read(fixture(name)).unwrap()).unwrap()
}

fn page(cases: &Value, case: &str, scale: f64) -> (HeadlessApp, Document) {
    let size = |index: usize| cases["viewport"][index].as_f64().unwrap();
    let mut app = HeadlessApp::with_options(
        ViewportMetrics::from_logical_size(size(0), size(1), scale).unwrap(),
        EngineOptions {
            raster_configuration: RasterConfiguration::chromium_linux_lcd(),
        },
    )
    .unwrap();
    let document = app.document().clone();
    document
        .adopt_stylesheet(&StyleSheet::parse(cases["style"].as_str().unwrap()).unwrap())
        .unwrap();
    append(&document, cases["cases"][case].as_str().unwrap());
    app.run_until_idle().unwrap();
    (app, document)
}

/// Append the elements of a case, whose attributes are in double quotes, to
/// the body.
fn append(document: &Document, markup: &str) {
    let mut open = vec![(document.body(), Namespace::Html)];
    for chunk in markup.split('<').skip(1) {
        let (tag, _) = chunk.split_once('>').unwrap();
        if tag.starts_with('/') {
            open.pop();
            continue;
        }
        let (tag, empty) = tag
            .strip_suffix('/')
            .map_or((tag, false), |tag| (tag, true));
        let (name, mut rest) = tag.split_once(' ').unwrap_or((tag, ""));
        let (parent, outer) = open.last().unwrap().clone();
        let namespace = if name == "svg" { Namespace::Svg } else { outer };
        let element = Element::create_ns(document, namespace, name).unwrap();
        while !rest.trim_start().is_empty() {
            let (name, after) = rest.trim_start().split_once("=\"").unwrap();
            let (value, after) = after.split_once('"').unwrap();
            element.set_attribute(name, value).unwrap();
            rest = after;
        }
        parent.append_child(&element).unwrap();
        if !empty {
            open.push((element, namespace));
        }
    }
}

fn decode(data: &[u8]) -> (u32, u32, Vec<[u8; 3]>) {
    let mut decoder = png::Decoder::new(std::io::Cursor::new(data));
    decoder.set_transformations(png::Transformations::normalize_to_color8());
    let mut reader = decoder.read_info().unwrap();
    let mut buffer = vec![0; reader.output_buffer_size().unwrap()];
    let info = reader.next_frame(&mut buffer).unwrap();
    let pixels = buffer[..info.buffer_size()]
        .chunks(info.color_type.samples())
        .map(|p| [p[0], p[1], p[2]])
        .collect();
    (info.width, info.height, pixels)
}

#[test]
fn an_outer_svg_clips_as_in_pinned_chromium() {
    let cases = read_json("cases.json");
    let mut found = Vec::new();
    let mut report = String::new();
    for scale in SCALES {
        for case in cases["cases"].as_object().unwrap().keys() {
            let (_app, document) = page(&cases, case, scale.parse().unwrap());
            let png = document.render_to_png_buffer().unwrap();
            if let Some(directory) = std::env::var_os("PIXEL_OUT") {
                let file = PathBuf::from(directory).join(format!("{case}@{scale}.png"));
                std::fs::write(file, &png).unwrap();
            }
            let expected = decode(&std::fs::read(fixture(&format!("{case}@{scale}.png"))).unwrap());
            let actual = decode(&png);
            assert_eq!((actual.0, actual.1), (expected.0, expected.1), "{case}");
            let mut largest = 0;
            let mut differing = 0;
            for (a, b) in actual.2.iter().zip(&expected.2) {
                let by = (0..3).map(|i| a[i].abs_diff(b[i])).max().unwrap();
                largest = largest.max(by);
                differing += usize::from(by > 0);
            }
            if differing > 0 {
                found.push((case.as_str(), scale, differing));
                report +=
                    &format!("(\"{case}\", \"{scale}\", {differing}), // at most {largest}\n");
            }
        }
    }
    assert!(found == PIXEL_GAPS, "differing pixels:\n{report}");
}

#[test]
fn a_pointer_hits_what_an_outer_svg_leaves_as_in_pinned_chromium() {
    let cases = read_json("cases.json");
    let oracle = read_json("chromium-linux.json");
    assert_eq!(oracle["chromium"], "147.0.7727.50");
    let mut differences = Vec::new();
    for case in cases["cases"].as_object().unwrap().keys() {
        let (_app, document) = page(&cases, case, 1.0);
        for (row, expected) in oracle["records"][case]["hits"]
            .as_array()
            .unwrap()
            .iter()
            .enumerate()
        {
            let y = (row * 10 + 5) as f32;
            let hits: Vec<_> = (0..expected.as_array().unwrap().len())
                .map(|column| {
                    let x = (column * 10 + 5) as f32;
                    let mut hit = document.hit_test(x, y).unwrap();
                    while let Some(element) = hit {
                        if let Some(id) = element.get_attribute("id").unwrap() {
                            return id;
                        }
                        hit = element.parent().unwrap();
                    }
                    String::new()
                })
                .collect();
            if json!(hits) != *expected {
                differences.push(format!("{case} at y={y}:\n  {}\n  {expected}", json!(hits)));
            }
        }
    }
    let gaps = differences
        .iter()
        .map(|difference| HIT_GAPS.iter().find(|gap| difference.starts_with(**gap)));
    assert!(
        gaps.eq(HIT_GAPS.iter().map(Some)),
        "{}",
        differences.join("\n")
    );
}

#[test]
fn elements_with_display_contents_have_no_box_in_an_outer_svg() {
    let cases = read_json("cases.json");
    let oracle = read_json("chromium-linux.json");
    let mut compared = 0;
    for case in cases["cases"].as_object().unwrap().keys() {
        if !case.starts_with("contents-") {
            continue;
        }
        let (_app, document) = page(&cases, case, 1.0);
        for (id, expected) in oracle["records"][case]["rects"].as_object().unwrap() {
            let element = document.element_by_id(id).unwrap().unwrap();
            let rect = element
                .bounding_rect()
                .unwrap()
                .map_or([0.0; 4], |rect| [rect.x, rect.y, rect.width, rect.height]);
            let expected: [f32; 4] = serde_json::from_value(expected.clone()).unwrap();
            assert_eq!(rect, expected, "{case}: {id}");
            compared += 1;
        }
    }
    assert_eq!(compared, 35);
}
