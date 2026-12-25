//! Inline SVG through the document: the captures of Chromium 147.0.7727.50
//! that `div-svg` is checked against, laid out, styled and painted by an
//! application's document instead of the library's own test harness.
//!
//! Each sheet is built as its page was (`tools/svg/paint_corpus.py`,
//! `tools/svg/lucide_corpus.py`): one absolutely positioned `div` for each
//! case, with the case's markup created as SVG elements. The whole sheet is
//! rendered once and compared slot by slot. What differs is listed in
//! `tests/fidelity/fixtures/inline-svg-v1/known-gaps.txt`.
//! `DIV_SVG_PAINT_DUMP=<dir>` writes Div's sheets.

#![cfg(feature = "testing")]

use std::collections::BTreeMap;
use std::path::PathBuf;

use div::typed_style::{parse_css_color, parse_literal, StyleProperty, StyleValue};
use div::{
    AttributeNamespace, Document, Element, EngineOptions, Namespace, RasterConfiguration,
    ViewportMetrics,
};
use serde_json::Value;

const PLATFORM: &str = if cfg!(windows) { "windows" } else { "linux" };
const GAPS: &str = include_str!("../../../tests/fidelity/fixtures/inline-svg-v1/known-gaps.txt");
const INK: &str = "#09090b";

fn fixtures(set: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../tests/fidelity/fixtures")
        .join(set)
}

/// Append the elements of the corpus's generated markup to `parent`. Text is
/// not in any case this test reads.
fn append(document: &Document, parent: &Element, markup: &str) {
    let mut open = vec![parent.clone()];
    for chunk in markup.split('<').skip(1) {
        if chunk.starts_with('/') {
            open.pop();
            continue;
        }
        let body = chunk.split('>').next().unwrap();
        let (body, empty) = match body.strip_suffix('/') {
            Some(body) => (body, true),
            None => (body, false),
        };
        let name_end = body.find(|c: char| c.is_whitespace()).unwrap_or(body.len());
        let element = Element::create_ns(document, Namespace::Svg, &body[..name_end]).unwrap();
        let mut rest = body[name_end..].trim_start();
        while !rest.is_empty() {
            let (name, after) = rest.split_once("=\"").unwrap();
            let (value, after) = after.split_once('"').unwrap();
            if name == "xlink:href" {
                element
                    .set_attribute_ns(AttributeNamespace::XLink, name, value)
                    .unwrap();
            } else if name != "xmlns" {
                element.set_attribute(name, value).unwrap();
            }
            rest = after.trim_start();
        }
        open.last().unwrap().append_child(&element).unwrap();
        if !empty {
            open.push(element);
        }
    }
}

fn set(element: &Element, name: &str, value: &str) {
    let property = StyleProperty::from_css_name(name).unwrap();
    let value = match parse_css_color(value) {
        Some(color) => StyleValue::Color(color),
        None => parse_literal(property, value).unwrap(),
    };
    element.set_property(property, value).unwrap();
}

fn slot(document: &Document, parent: &Element, left: f64, top: f64) -> Element {
    let slot = Element::create(document, "div").unwrap();
    set(&slot, "position", "absolute");
    set(&slot, "left", &format!("{left}px"));
    set(&slot, "top", &format!("{top}px"));
    parent.append_child(&slot).unwrap();
    slot
}

struct Case {
    id: String,
    /// The compared rectangle, in device pixels.
    frame: (usize, usize, usize, usize),
}

fn number(value: &Value) -> f64 {
    value.as_f64().unwrap()
}

/// Build one case's slot and give its compared rectangle.
fn build(document: &Document, body: &Element, case: &Value, scale: f64) -> Case {
    let markup = case["svg"].as_str().unwrap();
    let (container, frame) = if let Some(size) = case["slot"].as_array() {
        let size: Vec<f64> = size.iter().map(number).collect();
        let outer = slot(document, body, size[0], size[1]);
        set(&outer, "width", &format!("{}px", size[2]));
        set(&outer, "height", &format!("{}px", size[3]));
        set(
            &outer,
            "background-color",
            case["background"].as_str().unwrap(),
        );
        set(&outer, "color", case["ink"].as_str().unwrap());
        let inner = slot(
            document,
            &outer,
            number(&case["x"]) - size[0],
            number(&case["y"]) - size[1],
        );
        (inner, (size[0], size[1], size[2], size[3]))
    } else {
        let (x, y) = (number(&case["x"]), number(&case["y"]));
        let offset = &case["offset"];
        (
            slot(
                document,
                body,
                x + number(&offset[0]),
                y + number(&offset[1]),
            ),
            // The box plus one CSS pixel, which holds a root moved by
            // snapping.
            (
                x,
                y,
                number(&case["width"]) + 1.0,
                number(&case["height"]) + 1.0,
            ),
        )
    };
    append(document, &container, markup);
    let svg = container.first_child().unwrap().unwrap();
    set(&svg, "display", "block");
    Case {
        id: case["id"].as_str().unwrap().to_owned(),
        frame: (
            (frame.0 * scale) as usize,
            (frame.1 * scale) as usize,
            (frame.2 * scale) as usize,
            (frame.3 * scale) as usize,
        ),
    }
}

/// A PNG as opaque RGB rows.
fn decode(path: &std::path::Path) -> (usize, usize, Vec<[u8; 3]>) {
    let mut decoder = png::Decoder::new(std::io::BufReader::new(
        std::fs::File::open(path).expect("open the sheet"),
    ));
    decoder.set_transformations(png::Transformations::normalize_to_color8());
    let mut reader = decoder.read_info().unwrap();
    let mut data = vec![0; reader.output_buffer_size().unwrap()];
    let info = reader.next_frame(&mut data).unwrap();
    let channels = info.color_type.samples();
    let pixels = data[..info.buffer_size()]
        .chunks_exact(channels)
        .map(|pixel| [pixel[0], pixel[1], pixel[2]])
        .collect();
    (info.width as usize, info.height as usize, pixels)
}

/// The differing cases of one set as `(set scale id) -> (pixels, largest
/// channel difference)`.
fn differences(set_name: &str, total: &mut usize) -> BTreeMap<String, (usize, u8)> {
    let directory = fixtures(set_name);
    let capture: Value = serde_json::from_str(
        &std::fs::read_to_string(directory.join(format!("chromium-{PLATFORM}.json"))).unwrap(),
    )
    .unwrap();
    let captured_on = if cfg!(windows) { "win32" } else { "linux" };
    assert_eq!(capture["platform"], captured_on);
    assert_eq!(capture["pinned"], true);
    assert_eq!(capture["chromium"], "Chrome/147.0.7727.50");
    let mut found = BTreeMap::new();
    for sheet in capture["sheets"].as_array().unwrap() {
        let scale = number(&sheet["scale"]);
        let (width, height) = (number(&sheet["width"]), number(&sheet["height"]));
        let document = Document::with_options(
            ViewportMetrics::from_logical_size(width, height, scale).unwrap(),
            EngineOptions {
                raster_configuration: RasterConfiguration::default(),
            },
        )
        .unwrap();
        let body = document.body();
        set(&body, "margin", "0px");
        set(&body, "overflow", "hidden");
        set(&body, "background-color", "white");
        set(&body, "color", INK);
        let cases: Vec<Case> = sheet["cases"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|case| case["kind"].as_str().is_none_or(|kind| kind == "inline"))
            .map(|case| build(&document, &body, case, scale))
            .collect();
        let bitmap = document.render_to_bitmap().unwrap();
        let (sheet_width, sheet_height, expected) =
            decode(&directory.join(sheet["png"].as_str().unwrap()));
        assert_eq!(
            (bitmap.width() as usize, bitmap.height() as usize),
            (sheet_width, sheet_height)
        );
        if let Some(dump) = std::env::var_os("DIV_SVG_PAINT_DUMP") {
            let dump = PathBuf::from(dump);
            std::fs::create_dir_all(&dump).unwrap();
            document
                .render_to_png(dump.join(format!("{set_name}-{scale}x.png")))
                .unwrap();
        }
        let stride = bitmap.stride();
        for case in cases {
            *total += 1;
            let (left, top, width, height) = case.frame;
            let (mut count, mut largest) = (0, 0);
            for y in top..(top + height).min(sheet_height) {
                for x in left..(left + width).min(sheet_width) {
                    let actual = &bitmap.pixels()[y * stride + x * 4..][..3];
                    let expected = expected[y * sheet_width + x];
                    let difference = (0..3)
                        .map(|i| actual[i].abs_diff(expected[i]))
                        .max()
                        .unwrap();
                    if difference > 0 {
                        count += 1;
                        largest = largest.max(difference);
                    }
                }
            }
            if count > 0 {
                found.insert(format!("{set_name} {scale}x {}", case.id), (count, largest));
            }
        }
    }
    found
}

/// Compare a set with its capture. Every difference must be listed with its
/// size, and every listed one must still differ.
fn check(set_name: &str) {
    let mut total = 0;
    let found = differences(set_name, &mut total);
    let listed: BTreeMap<String, (usize, u8)> = GAPS
        .lines()
        .filter(|line| !line.is_empty() && !line.starts_with('#'))
        .map(|line| line.split_whitespace().collect::<Vec<_>>())
        .filter(|parts| parts[0] == PLATFORM && parts[1] == set_name)
        .map(|parts| {
            (
                parts[1..4].join(" "),
                (parts[4].parse().unwrap(), parts[5].parse().unwrap()),
            )
        })
        .collect();
    eprintln!("{set_name}: {} of {total} exact", total - found.len());
    if found != listed {
        for (id, (count, largest)) in &found {
            if listed.get(id) != Some(&(*count, *largest)) {
                eprintln!("{PLATFORM} {id} {count} {largest}");
            }
        }
        for id in listed.keys().filter(|id| !found.contains_key(*id)) {
            eprintln!("now exact: {id}");
        }
        panic!("{set_name}: the differences are not the listed ones");
    }
}

#[test]
fn shapes_match_chromium() {
    check("svg-paint-v1");
}

#[test]
fn strokes_and_charts_match_chromium() {
    check("svg-paint-v2");
}

#[test]
fn clip_paths_match_chromium() {
    check("svg-paint-v3");
}

#[test]
fn gradients_and_patterns_match_chromium() {
    check("svg-paint-v4");
}

#[test]
fn masks_match_chromium() {
    check("svg-paint-v5");
}

#[test]
fn use_and_symbol_match_chromium() {
    check("svg-paint-v6");
}

#[test]
fn markers_match_chromium() {
    check("svg-paint-v7");
}

/// RFC 0009's Lucide gate, its inline half. Captured on Linux only.
#[cfg(target_os = "linux")]
#[test]
fn lucide_icons_match_chromium() {
    check("svg-lucide-v1");
}
