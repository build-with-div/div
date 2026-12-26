//! Details of inline SVG and of `::backdrop` against pinned Chromium 147:
//! group opacity folded past shapes that draw nothing, conditional
//! processing attributes and `switch`, the cascade of `transform`, filters,
//! and backdrops with lengths under a device scale.
//!
//! The cases are in `tests/fidelity/fixtures/area-paint-v1`: `svg.txt`, one
//! 60 by 50 cell each on one sheet, and `backdrops.txt`, one page each. The
//! frames beside them are Chromium's; recapture them with
//! `tools/qualification/capture_area_paint_oracle.py`. Each case is built
//! through the public API and compared pixel for pixel.

#![cfg(feature = "testing")]

#[path = "support/recorded_fonts.rs"]
mod recorded_fonts;

use std::collections::BTreeMap;

use div::prelude::*;
use div::typed_style::{parse_literal, parse_style_attribute, Declaration, StyleProperty};
use div::{Namespace, Style, ViewportMetrics};

const FIXTURE: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../tests/fidelity/fixtures/area-paint-v1"
);
const COLUMNS: usize = 10;
const CELL: (usize, usize) = (60, 50);

/// The cells that differ from Chromium, by scale and case.
const SVG_GAPS: &[&str] = &[];

fn cases(name: &str) -> Vec<(String, String)> {
    std::fs::read_to_string(format!("{FIXTURE}/{name}"))
        .unwrap()
        .lines()
        .filter(|line| !line.trim().is_empty() && !line.starts_with('#'))
        .map(|line| {
            let (case, text) = line.split_once('|').unwrap();
            (case.trim().to_owned(), text.trim().to_owned())
        })
        .collect()
}

/// Append the elements of a case's markup, which has no text.
fn append(document: &Document, parent: &Element, markup: &str) {
    let mut open = vec![parent.clone()];
    for chunk in markup.split('<').skip(1) {
        if chunk.starts_with('/') {
            open.pop();
            continue;
        }
        let body = chunk.rsplit_once('>').unwrap().0;
        let (body, empty) = match body.strip_suffix('/') {
            Some(body) => (body, true),
            None => (body, false),
        };
        let name_end = body.find(' ').unwrap_or(body.len());
        let element = Element::create_ns(document, Namespace::Svg, &body[..name_end]).unwrap();
        let mut rest = body[name_end..].trim_start();
        while !rest.is_empty() {
            let (name, after) = rest.split_once("=\"").unwrap();
            let (value, after) = after.split_once('"').unwrap();
            element.set_attribute(name, value).unwrap();
            rest = after.trim_start();
        }
        open.last().unwrap().append_child(&element).unwrap();
        if !empty {
            open.push(element);
        }
    }
}

struct Image {
    width: usize,
    height: usize,
    pixels: Vec<[u8; 3]>,
}

fn decode(bytes: &[u8]) -> Image {
    let mut decoder = png::Decoder::new(std::io::Cursor::new(bytes));
    decoder.set_transformations(png::Transformations::normalize_to_color8());
    let mut reader = decoder.read_info().unwrap();
    let mut data = vec![0; reader.output_buffer_size().unwrap()];
    let info = reader.next_frame(&mut data).unwrap();
    Image {
        width: info.width as usize,
        height: info.height as usize,
        pixels: data[..info.buffer_size()]
            .chunks_exact(info.color_type.samples())
            .map(|pixel| [pixel[0], pixel[1], pixel[2]])
            .collect(),
    }
}

/// Div's frame and Chromium's.
fn frames(document: &Document, name: &str) -> (Image, Image) {
    let png = document.render_to_png_buffer().unwrap();
    if let Some(dump) = std::env::var_os("DIV_AREA_PAINT_DUMP") {
        std::fs::write(std::path::Path::new(&dump).join(name), &png).unwrap();
    }
    let actual = decode(&png);
    let expected = decode(&std::fs::read(format!("{FIXTURE}/{name}")).unwrap());
    assert_eq!(
        (actual.width, actual.height),
        (expected.width, expected.height),
        "{name}"
    );
    (actual, expected)
}

fn document(width: usize, height: usize, scale: f64) -> Document {
    let document = Document::with_viewport_metrics(
        ViewportMetrics::from_logical_size(width as f64, height as f64, scale).unwrap(),
    )
    .unwrap();
    document
        .body()
        .set_attribute("style", "margin: 0; overflow: hidden; background: white")
        .unwrap();
    document
}

#[test]
fn svg_details_match_chromium() {
    let cases = cases("svg.txt");
    let rows = cases.len().div_ceil(COLUMNS);
    let mut differing = BTreeMap::new();
    for scale in [1, 2] {
        let document = document(COLUMNS * CELL.0, rows * CELL.1, scale as f64);
        for (index, (_, markup)) in cases.iter().enumerate() {
            let cell = Element::create(&document, "div").unwrap();
            cell.set_attribute(
                "style",
                &format!(
                    "position: absolute; left: {}px; top: {}px",
                    index % COLUMNS * CELL.0,
                    index / COLUMNS * CELL.1
                ),
            )
            .unwrap();
            document.body().append_child(&cell).unwrap();
            append(&document, &cell, markup);
            let svg = cell.first_child().unwrap().unwrap();
            svg.set_property(
                StyleProperty::Display,
                parse_literal(StyleProperty::Display, "block").unwrap(),
            )
            .unwrap();
        }
        let (actual, expected) = frames(&document, &format!("svg-{scale}.png"));
        for (index, (case, _)) in cases.iter().enumerate() {
            let (left, top) = (
                index % COLUMNS * CELL.0 * scale,
                index / COLUMNS * CELL.1 * scale,
            );
            let mut pixels = 0;
            let mut largest = 0;
            for y in top..top + CELL.1 * scale {
                for x in left..left + CELL.0 * scale {
                    let at = y * actual.width + x;
                    let (a, b) = (actual.pixels[at], expected.pixels[at]);
                    if a != b {
                        pixels += 1;
                        largest = (0..3)
                            .map(|c| a[c].abs_diff(b[c]))
                            .max()
                            .max(Some(largest))
                            .unwrap();
                    }
                }
            }
            if pixels > 0 {
                differing.insert(format!("{scale} {case}"), (pixels, largest));
            }
        }
    }
    let found: Vec<&str> = differing.keys().map(String::as_str).collect();
    assert_eq!(found, SVG_GAPS, "{differing:#?}");
}

/// Declarations as `set_backdrop_style` takes them.
fn declarations(text: &str) -> Style {
    let parsed = parse_style_attribute(text);
    assert!(parsed.dropped.is_empty(), "{text}: {:?}", parsed.dropped);
    parsed
        .declarations
        .into_iter()
        .map(|declaration| Declaration {
            property: declaration.property,
            value: declaration.value,
        })
        .collect()
}

#[test]
fn backdrop_lengths_match_chromium_at_every_scale() {
    let mut differing = Vec::new();
    for (case, text) in cases("backdrops.txt") {
        for scale in ["1", "1.5", "2"] {
            let document = document(200, 160, scale.parse().unwrap());
            let dialog = Element::create(&document, "dialog").unwrap();
            dialog
                .set_attribute(
                    "style",
                    "margin: 0; padding: 0; border: none; outline: none; width: 10px; \
                     height: 10px; font-size: 10px; background-color: rgb(0, 255, 0)",
                )
                .unwrap();
            dialog.set_backdrop_style(&declarations(&text)).unwrap();
            document.body().append_child(&dialog).unwrap();
            dialog.show_modal().unwrap();
            let (actual, expected) = frames(&document, &format!("backdrop-{case}-{scale}.png"));
            let pixels = std::iter::zip(&actual.pixels, &expected.pixels)
                .filter(|(a, b)| a != b)
                .count();
            if pixels > 0 {
                differing.push((case.clone(), scale, pixels));
            }
        }
    }
    assert_eq!(differing, []);
}
