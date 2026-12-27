//! Pinned Chromium 147's printed pages (the `print-v1` fixture): page sizes,
//! breaks, `@page` rules, margin boxes and page numbers.
//!
//! The recording has each page as filled rectangles in painting order, read
//! from the PDF that Chromium writes. This test paints them, and every pixel
//! of Div's page must be the same. `PRINT_CASE=name` prints the cases whose
//! names start with `name`; `PRINT_ORACLE=file` reads another recording.

use div::prelude::*;
use div::{FontFaceDescriptor, PageMargins, PrintOptions, StylePreset, StyleSheet};
use serde_json::Value;

const ORACLE: &str = include_str!("../../../tests/fidelity/fixtures/print-v1/chromium-linux.json");
const GAPS: &str = include_str!("../../../tests/fidelity/fixtures/print-v1/div-gaps.json");
const AHEM: &[u8] = include_bytes!("../../div-text/fonts/Ahem.ttf");

fn append(document: &Document, parent: &Element, tree: &Value) {
    if let Some(text) = tree.as_str() {
        parent.append_text_node(text).unwrap();
        return;
    }
    let tree = tree.as_array().unwrap();
    let (tag, class) = match tree[0].as_str().unwrap().split_once('.') {
        Some((tag, class)) => (tag, class),
        None => (tree[0].as_str().unwrap(), ""),
    };
    let element = Element::create(document, tag).unwrap();
    if !class.is_empty() {
        element.set_attribute("class", class).unwrap();
    }
    element
        .set_attribute("style", tree[1].as_str().unwrap())
        .unwrap();
    parent.append_child(&element).unwrap();
    for child in &tree[2..] {
        append(document, &element, child);
    }
}

fn document(case: &Value) -> Document {
    let viewport = ViewportMetrics::from_logical_size(800.0, 600.0, 1.0).unwrap();
    let document = Document::with_viewport_metrics(viewport).unwrap();
    document.set_style_preset(StylePreset::BROWSER).unwrap();
    document
        .register_font_face(AHEM, FontFaceDescriptor::new("Ahem"))
        .unwrap();
    let (sheet, _) = StyleSheet::from_css(case["css"].as_str().unwrap());
    document.adopt_stylesheet(&sheet).unwrap();
    for child in case["body"].as_array().unwrap() {
        append(&document, &document.body(), child);
    }
    document
}

fn options(case: &Value) -> PrintOptions {
    let mut options = PrintOptions::default();
    let set = &case["options"];
    options.landscape = set["landscape"].as_bool().unwrap_or(false);
    if let Some(margins) = set["margins"].as_array() {
        let side = |index: usize| margins[index].as_f64().unwrap() * 96.0;
        options.margins = PageMargins {
            top: side(0),
            right: side(1),
            bottom: side(2),
            left: side(3),
        };
    }
    options
}

fn color(text: &str) -> [u8; 4] {
    let part = |at: usize| u8::from_str_radix(&text[at..at + 2], 16).unwrap();
    [part(1), part(3), part(5), 255]
}

/// Chromium's page as pixels, or `None` where an edge is between two pixels.
fn picture(page: &Value, width: usize, height: usize) -> Option<Vec<[u8; 4]>> {
    let mut pixels = vec![[255; 4]; width * height];
    for rect in page["rects"].as_array().unwrap() {
        let side = |index: usize| rect[index].as_f64().unwrap();
        let [left, top, across, down] = [side(0), side(1), side(2), side(3)];
        if [left, top, across, down].iter().any(|one| one.fract() != 0.0) {
            return None;
        }
        let color = color(rect[4].as_str().unwrap());
        let end = |start: f64, length: f64, limit: usize| ((start + length) as usize).min(limit);
        for y in top as usize..end(top, down, height) {
            for x in left as usize..end(left, across, width) {
                pixels[y * width + x] = color;
            }
        }
    }
    Some(pixels)
}

/// What is different on a page, or `None`.
fn difference(found: &div::PrintedPage, expected: &Value) -> Option<String> {
    let size = |index: usize| expected["size"][index].as_f64().unwrap();
    // A PDF of Chromium has pages of whole 1/300 inches, so only a size that
    // is one can be compared as it is.
    let same = |found: f64, recorded: f64| {
        if found.fract() == 0.0 && (found * 3.125).fract() == 0.0 {
            found == recorded
        } else {
            (found - recorded).abs() < 1.0
        }
    };
    let (width, height) = found.size;
    if !(same(width, size(0)) && same(height, size(1))) {
        return Some(format!("size {:?}, Chrome {}", found.size, expected["size"]));
    }
    let bitmap = found.rasterize().unwrap();
    let (width, height) = (bitmap.width as usize, bitmap.height as usize);
    let expected_pixels = picture(expected, width, height)?;
    let wrong: Vec<_> = (0..width * height)
        .filter(|&at| bitmap.pixels[at * 4..at * 4 + 4] != expected_pixels[at])
        .collect();
    let (first, last) = (wrong.first()?, wrong.last()?);
    let left = wrong.iter().map(|at| at % width).min()?;
    let right = wrong.iter().map(|at| at % width).max()?;
    let at = first * 4;
    Some(format!(
        "{} pixels in {left},{} to {right},{}, the first {:?}, Chrome {:?}",
        wrong.len(),
        first / width,
        last / width,
        &bitmap.pixels[at..at + 4],
        expected_pixels[*first],
    ))
}

fn different(case: &Value) -> Vec<String> {
    let printed = match document(case).print(&options(case)) {
        Ok(printed) => printed,
        Err(error) => return vec![error.to_string()],
    };
    let expected = case["pages"].as_array().unwrap();
    let mut wrong = Vec::new();
    if printed.pages.len() != expected.len() {
        wrong.push(format!(
            "{} pages, Chrome {}",
            printed.pages.len(),
            expected.len()
        ));
    }
    for (index, (page, expected)) in printed.pages.iter().zip(expected).enumerate() {
        if let Some(difference) = difference(page, expected) {
            wrong.push(format!("page {}: {difference}", index + 1));
        }
        let mut text: Vec<char> = (page.margin_text() + &page.text()).chars().collect();
        let mut recorded: Vec<char> = expected["text"].as_str().unwrap().chars().collect();
        for one in [&mut text, &mut recorded] {
            one.retain(|character| !character.is_whitespace());
            one.sort_unstable();
        }
        if text != recorded {
            wrong.push(format!(
                "page {}: text {:?} {:?}, Chrome {}",
                index + 1,
                page.margin_text(),
                page.text(),
                expected["text"]
            ));
        }
    }
    wrong
}

#[test]
fn printed_pages_are_chromes() {
    let other = std::env::var("PRINT_ORACLE").map(|path| std::fs::read_to_string(path).unwrap());
    let oracle: Value = serde_json::from_str(other.as_deref().unwrap_or(ORACLE)).unwrap();
    let gaps: Value = serde_json::from_str(GAPS).unwrap();
    let only = std::env::var("PRINT_CASE").ok();
    let mut unexpected = Vec::new();
    let mut found = 0;
    for (name, case) in oracle["cases"].as_object().unwrap() {
        if only.as_ref().is_some_and(|only| !name.starts_with(only)) {
            continue;
        }
        let wrong = different(case);
        let is_gap = gaps["cases"].get(name).is_some();
        if only.is_some() || (other.is_ok() && !wrong.is_empty()) {
            println!("{name}: {}", wrong.join("; "));
        }
        found += usize::from(wrong.is_empty());
        if wrong.is_empty() == is_gap {
            unexpected.push(match is_gap {
                true => format!("{name} is Chrome's now: take it out of div-gaps.json"),
                false => format!("{name}: {}", wrong.join("; ")),
            });
        }
    }
    println!("{found} cases are Chrome's");
    assert!(unexpected.is_empty(), "{}", unexpected.join("\n"));
}
