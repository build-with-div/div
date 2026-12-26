//! Line widths at real zoom, and `clip-path` and `mask` references on boxes,
//! against Chromium 147.0.7727.50 (`style-fixes-v1`,
//! `tools/qualification/capture_style_fixes_oracle.py`).

#![cfg(feature = "testing")]

#[path = "support/recorded_fonts.rs"]
mod recorded_fonts;

use std::path::PathBuf;

use div::{Document, Element, EngineOptions, Namespace, RasterConfiguration, ViewportMetrics};
use serde_json::Value;

fn directory() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../tests/fidelity/fixtures/style-fixes-v1")
}

fn fixture() -> Value {
    let text = std::fs::read_to_string(directory().join("chromium-linux.json")).unwrap();
    serde_json::from_str(&text).unwrap()
}

fn document(scale: f64) -> Document {
    let document = Document::with_options(
        ViewportMetrics::from_logical_size(200.0, 160.0, scale).unwrap(),
        EngineOptions {
            raster_configuration: RasterConfiguration::default(),
        },
    )
    .unwrap();
    document.body().set_attribute("style", "margin:0").unwrap();
    document
}

/// Append the captured page's elements to `parent`; its only text is white
/// space between them. The elements are returned in document order.
fn append(document: &Document, parent: &Element, markup: &str) -> Vec<Element> {
    let mut open = vec![(parent.clone(), Namespace::Html)];
    let mut all = Vec::new();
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
        let (name, mut rest) = body.split_once(' ').unwrap_or((body, ""));
        let (parent, outer) = open.last().unwrap().clone();
        let namespace = if name == "svg" { Namespace::Svg } else { outer };
        let element = Element::create_ns(document, namespace, name).unwrap();
        while let Some((name, after)) = rest.trim_start().split_once("=\"") {
            let (value, after) = after.split_once('"').unwrap();
            element.set_attribute(name, value).unwrap();
            rest = after;
        }
        parent.append_child(&element).unwrap();
        all.push(element.clone());
        if !empty {
            open.push((element, namespace));
        }
    }
    all
}

#[test]
fn line_widths_are_rounded_once_at_every_scale() {
    let fixture = fixture();
    let mut checked = 0;
    for (name, widths) in fixture["line_widths"].as_object().unwrap() {
        let scale: f64 = name.parse().unwrap();
        let document = document(scale);
        for (width, captured) in widths.as_object().unwrap() {
            let outer = Element::create(&document, "div").unwrap();
            let style = format!(
                "font-size:16px;border-style:solid;width:10px;height:10px;\
                 border-width:{width} 0 0 {width}"
            );
            outer.set_attribute("style", &style).unwrap();
            document.body().append_child(&outer).unwrap();
            let inner = Element::create(&document, "div").unwrap();
            inner
                .set_attribute(
                    "style",
                    "border-style:solid;border-width:inherit;width:10px;height:10px",
                )
                .unwrap();
            outer.append_child(&inner).unwrap();
            let expected = captured[0][1].as_str().unwrap();
            let expected: f64 = expected.strip_suffix("px").unwrap().parse().unwrap();
            for element in [&outer, &inner] {
                let rect = element.bounding_rect().unwrap().unwrap();
                let used = f64::from(rect.width) - 10.0;
                assert!(
                    (used - expected).abs() < 1e-3,
                    "{width} at {scale}: {used}, Chromium {expected}"
                );
                checked += 1;
            }
        }
    }
    assert_eq!(checked, 5 * 14 * 2);
}

/// Pages that differ. An absolutely positioned box whose containing block is
/// outside a clipped ancestor is painted from that containing block, so the
/// ancestor's effects do not reach it; Chromium clips it.
const GAPS: &[&str] = &["clip-containing-block"];

fn decode(name: &str) -> (usize, usize, Vec<[u8; 3]>) {
    let file = std::fs::File::open(directory().join(format!("{name}.png"))).unwrap();
    let mut reader = png::Decoder::new(std::io::BufReader::new(file))
        .read_info()
        .unwrap();
    let mut pixels = vec![0; reader.output_buffer_size().unwrap()];
    let info = reader.next_frame(&mut pixels).unwrap();
    let channels = info.color_type.samples();
    let pixels = pixels[..info.buffer_size()]
        .chunks_exact(channels)
        .map(|pixel| [pixel[0], pixel[1], pixel[2]])
        .collect();
    (info.width as usize, info.height as usize, pixels)
}

#[test]
fn references_clip_and_mask_boxes_as_in_chromium() {
    let fixture = fixture();
    let mut failures = Vec::new();
    for name in fixture["frames"].as_object().unwrap().keys() {
        let (page, scale) = name.split_once('@').unwrap();
        let document = document(scale.parse().unwrap());
        let markup = fixture["pages"][page].as_str().unwrap();
        append(&document, &document.body(), markup);
        let png = document.render_to_png_buffer().unwrap();
        let mut reader = png::Decoder::new(std::io::Cursor::new(png))
            .read_info()
            .unwrap();
        let mut actual = vec![0; reader.output_buffer_size().unwrap()];
        let info = reader.next_frame(&mut actual).unwrap();
        let (width, height, expected) = decode(name);
        assert_eq!((info.width as usize, info.height as usize), (width, height));
        let different: Vec<_> = actual
            .chunks_exact(info.color_type.samples())
            .zip(&expected)
            .enumerate()
            .filter(|(_, (actual, expected))| actual[..3] != expected[..])
            .map(|(index, (actual, expected))| {
                (index % width, index / width, actual.to_vec(), *expected)
            })
            .collect();
        if GAPS.contains(&page) {
            assert!(
                !different.is_empty(),
                "{name}: a gap that closed leaves GAPS"
            );
        } else if let Some(first) = different.first() {
            failures.push(format!("{name}: {} pixels, {first:?}", different.len()));
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

/// CSS Masking 1, section 5: a clipped region gets no pointer events.
#[test]
fn a_clipped_part_of_a_box_is_not_hit() {
    let fixture = fixture();
    for scale in [1.0, 2.0] {
        for (page, inside, outside) in [
            ("clip-user", (45.0, 30.0), (100.0, 30.0)),
            ("clip-unit", (60.0, 70.0), (45.0, 30.0)),
        ] {
            let document = document(scale);
            let markup = fixture["pages"][page].as_str().unwrap();
            let all = append(&document, &document.body(), markup);
            let (clipped, child) = (&all[all.len() - 2], &all[all.len() - 1]);
            clipped.set_attribute("title", "clipped").unwrap();
            child.set_attribute("title", "clipped").unwrap();
            let hit = |(x, y)| {
                let target = document.hit_test(x, y).unwrap();
                target.is_some_and(|target| target.get_attribute("title").unwrap().is_some())
            };
            assert!(hit(inside), "{page} at {scale}");
            assert!(!hit(outside), "{page} at {scale}");
        }
    }
}
