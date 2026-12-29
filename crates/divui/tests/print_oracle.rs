//! Pinned Chromium 147's printed pages (the `print-v1` fixture): page sizes,
//! breaks, `@page` rules, margin boxes and page numbers.
//!
//! The recording has each page as filled rectangles in painting order, read
//! from the PDF that Chromium writes. This test paints them, and every pixel
//! of Div's page that no edge goes through must be the same. `DIV_PRINT_CASE=name` prints the cases whose
//! names start with `name`, or with one of a list with commas; `DIV_PRINT_ORACLE=file` reads another recording.
//! `DIV_PRINT_PDFS=directory` writes each case as a PDF file, which
//! `tools/qualification/check_print_pdfs.py` compares with the same recording,
//! and its pages as PNG files.

use std::collections::BTreeMap;

use div::prelude::*;
use div::{FontFaceDescriptor, LinkTarget, PageMargins, PrintOptions, StylePreset, StyleSheet};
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
    if let Some(style) = tree[1].as_str() {
        element.set_attribute("style", style).unwrap();
    }
    for (name, value) in tree[1].as_object().into_iter().flatten() {
        element
            .set_attribute(name, value.as_str().unwrap())
            .unwrap();
    }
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

/// Chromium's page as pixels, with `None` for one that an edge goes through:
/// the PDF file has the edge where it is, and Div's page has whole pixels.
fn picture(page: &Value, width: usize, height: usize) -> Vec<Option<[u8; 4]>> {
    let mut pixels = vec![Some([255; 4]); width * height];
    for rect in page["rects"].as_array().unwrap() {
        let side = |index: usize| rect[index].as_f64().unwrap();
        let [left, top, across, down] = [side(0), side(1), side(2), side(3)];
        let (right, bottom) = (left + across, top + down);
        let color = Some(color(rect[4].as_str().unwrap()));
        let end = |edge: f64, limit: usize| (edge.ceil() as usize).min(limit);
        for y in top as usize..end(bottom, height) {
            for x in left as usize..end(right, width) {
                let is_covered = x as f64 >= left
                    && y as f64 >= top
                    && (x + 1) as f64 <= right
                    && (y + 1) as f64 <= bottom;
                let pixel = &mut pixels[y * width + x];
                if is_covered {
                    *pixel = color;
                } else if *pixel != color {
                    *pixel = None;
                }
            }
        }
    }
    pixels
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
        return Some(format!(
            "size {:?}, Chrome {}",
            found.size, expected["size"]
        ));
    }
    let bitmap = found.rasterize().unwrap();
    let (width, height) = (bitmap.width as usize, bitmap.height as usize);
    let expected_pixels = picture(expected, width, height);
    let wrong: Vec<_> = (0..width * height)
        .filter(|&at| {
            expected_pixels[at].is_some_and(|pixel| bitmap.pixels[at * 4..at * 4 + 4] != pixel)
        })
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
        expected_pixels[*first].unwrap_or_default(),
    ))
}

/// For each target, how much of each pixel its links cover: 0 for nothing, 1
/// for a part and 2 for all of it. The links are cut in more or fewer pieces.
type Links = BTreeMap<String, Vec<u8>>;

fn links(links: Vec<([f64; 4], String)>, width: usize, height: usize) -> Links {
    let mut covered = Links::new();
    for ([left, top, across, down], target) in links {
        let pixels = covered
            .entry(target)
            .or_insert_with(|| vec![0; width * height]);
        let (right, bottom) = (left + across, top + down);
        for y in top.max(0.0) as usize..(bottom.ceil() as usize).min(height) {
            for x in left.max(0.0) as usize..(right.ceil() as usize).min(width) {
                let is_whole = x as f64 >= left
                    && y as f64 >= top
                    && (x + 1) as f64 <= right
                    && (y + 1) as f64 <= bottom;
                let pixel = &mut pixels[y * width + x];
                *pixel = (*pixel).max(1 + u8::from(is_whole));
            }
        }
    }
    covered
}

fn different_links(page: &div::PrintedPage, expected: &Value) -> Option<String> {
    let place = |number: u64, top: f64| format!("page {number} at {top:.1}");
    let found = page.links.iter().map(|link| {
        let rect = link.rect;
        let target = match &link.target {
            LinkTarget::Address(address) => address.clone(),
            LinkTarget::Page { number, top } => place(*number as u64, *top),
        };
        (
            [rect.x, rect.y, rect.width, rect.height].map(f64::from),
            target,
        )
    });
    // A link of Chromium that goes nowhere has no target.
    let recorded = expected["links"].as_array().into_iter().flatten();
    let recorded = recorded.filter(|link| !link[4].is_null()).map(|link| {
        let target = match link[4].as_str() {
            Some(address) => address.to_owned(),
            None => place(link[4][0].as_u64().unwrap(), link[4][1].as_f64().unwrap()),
        };
        (
            [0, 1, 2, 3].map(|side| link[side].as_f64().unwrap()),
            target,
        )
    });
    let (width, height) = (page.size.0.ceil() as usize, page.size.1.ceil() as usize);
    let recorded = links(recorded.collect(), width, height);
    let ours = links(found.collect(), width, height);
    let is_same = recorded.len() == ours.len()
        && recorded
            .iter()
            .zip(&ours)
            .all(|((target, one), (other, two))| {
                target == other && one.iter().zip(two).all(|(one, two)| one.abs_diff(*two) < 2)
            });
    (!is_same).then(|| format!("links {:?}, Chrome {}", page.links, expected["links"]))
}

fn different(name: &str, case: &Value) -> Vec<String> {
    let printed = match document(case).print(&options(case)) {
        Ok(printed) => printed,
        Err(error) => return vec![error.to_string()],
    };
    if let Ok(directory) = std::env::var("DIV_PRINT_PDFS") {
        let file = format!("{directory}/{}", name.replace(':', "="));
        std::fs::write(format!("{file}.pdf"), printed.to_pdf(name).unwrap()).unwrap();
        for page in &printed.pages {
            let picture = format!("{file}-{}.png", page.number);
            std::fs::write(picture, page.to_png().unwrap()).unwrap();
        }
    }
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
        if let Some(difference) = different_links(page, expected) {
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

/// What is different in each case, by its name. A few threads share the work.
fn differences(cases: Vec<(&String, &Value)>) -> BTreeMap<String, Vec<String>> {
    const THREADS: usize = 4;
    let cases = &cases;
    std::thread::scope(|scope| {
        let threads: Vec<_> = (0..THREADS)
            .map(|start| {
                scope.spawn(move || {
                    let part = cases.iter().skip(start).step_by(THREADS);
                    part.map(|(name, case)| (name.to_string(), different(name, case)))
                        .collect::<Vec<_>>()
                })
            })
            .collect();
        let found = threads.into_iter().flat_map(|one| one.join().unwrap());
        found.collect()
    })
}

#[test]
fn printed_pages_are_chromes() {
    let other =
        std::env::var("DIV_PRINT_ORACLE").map(|path| std::fs::read_to_string(path).unwrap());
    let oracle: Value = serde_json::from_str(other.as_deref().unwrap_or(ORACLE)).unwrap();
    let gaps: Value = serde_json::from_str(GAPS).unwrap();
    let only = std::env::var("DIV_PRINT_CASE").ok();
    let cases = oracle["cases"].as_object().unwrap().iter();
    let is_asked = |name: &str| {
        only.as_ref()
            .is_none_or(|only| only.split(',').any(|one| name.starts_with(one)))
    };
    let found = differences(cases.filter(|(name, _)| is_asked(name)).collect());
    let mut unexpected = Vec::new();
    for (name, wrong) in &found {
        if only.is_some() {
            println!("{name}: {}", wrong.join("; "));
        }
        match (wrong.is_empty(), gaps["cases"].get(name).is_some()) {
            (true, true) => unexpected.push(format!(
                "{name} is Chrome's now: take it out of div-gaps.json"
            )),
            (false, false) => unexpected.push(format!("{name}: {}", wrong.join("; "))),
            _ => {}
        }
    }
    let same = found.values().filter(|wrong| wrong.is_empty()).count();
    println!("{same} cases are Chrome's");
    assert!(unexpected.is_empty(), "{}", unexpected.join("\n"));
}
