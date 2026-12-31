//! The `text-emphasis` marks of whole pages against pinned Chromium 147
//! (`tests/fidelity/fixtures/emphasis-marks-v1`, captures 1 to 4, written by
//! `tools/qualification/capture_emphasis_marks_oracle.py`, which has the page).
//!
//! Each captured sequence sits alone in a 40px cell. The captures record the
//! first and last pixel column of every mark; here Div's own picture is
//! counted the same way.

// The embedded fonts do not cover every sequence. Use the same fallback
// fonts as the Linux captures even on a desktop with other fonts installed.
#[path = "support/recorded_fonts.rs"]
mod recorded_fonts;

use div::prelude::*;
use div::{Bitmap, EngineOptions, RasterConfiguration, StylePreset};
use serde_json::Value;

const COLUMNS: usize = 10;
const CELL: usize = 40;

/// Chrome 147 marks a nonspacing mark that stands alone in its run, and
/// `div_text::should_draw_emphasis_mark` does not (its documented gap).
const LONE_MARK: &str = "a\u{94D}";

/// Chrome 147 splits a ligature between its letters when any character of the
/// whole text is above U+00FF. Div decides by the text of the line: here the
/// character is on the next one.
const LIGATURE_BEFORE_A_LINE_BREAK: &str = "fi\n\u{153}";

struct Cell {
    text: String,
    marks: Vec<[i64; 2]>,
}

/// The sequences of all captures, in the Devanagari font or not.
fn cells(devanagari: bool) -> Vec<Cell> {
    let fixtures = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../tests/fidelity/fixtures/emphasis-marks-v1/chromium-linux-capture-"
    );
    let mut all = Vec::new();
    for capture in 1..=4 {
        let json = std::fs::read_to_string(format!("{fixtures}{capture}.json")).unwrap();
        let json: Value = serde_json::from_str(&json).unwrap();
        for cell in json["results"].as_array().unwrap() {
            let text: String = cell["input"]
                .as_array()
                .unwrap()
                .iter()
                .map(|hex| u32::from_str_radix(hex.as_str().unwrap(), 16).unwrap())
                .map(|code| char::from_u32(code).unwrap())
                .collect();
            if (cell["kind"] == "devanagari") == devanagari
                && text.chars().count() > 1
                && text != LONE_MARK
                && text != LIGATURE_BEFORE_A_LINE_BREAK
            {
                let marks = serde_json::from_value(cell["groups_x"].clone()).unwrap();
                all.push(Cell { text, marks });
            }
        }
    }
    all
}

/// A page of the cells, as the capture script builds it.
fn picture(cells: &[Cell], font: &'static [u8]) -> Bitmap {
    let viewport = ViewportMetrics::from_logical_size(400.0, 300.0, 1.0).unwrap();
    let options = EngineOptions {
        raster_configuration: RasterConfiguration::chromium(),
    };
    let document = Document::with_options(viewport, options).unwrap();
    document.set_style_preset(StylePreset::BROWSER).unwrap();
    document
        .register_font_face(
            std::sync::Arc::<[u8]>::from(font),
            FontFaceDescriptor::new("Captured"),
        )
        .unwrap();
    let body = document.body();
    body.set_attribute("style", "margin:0;background:#fff")
        .unwrap();
    for (index, cell) in cells.iter().enumerate() {
        let element = Element::create(&document, "div").unwrap();
        let (left, top) = (index % COLUMNS * CELL, index / COLUMNS * CELL);
        let style = format!(
            "position:absolute;left:{left}px;top:{top}px;width:40px;height:40px;overflow:hidden;\
             white-space:pre;font:20px/40px Captured;color:#000;text-align:center;\
             text-emphasis:filled dot rgb(0, 0, 255);text-emphasis-position:over right"
        );
        element.set_attribute("style", &style).unwrap();
        element.set_text(&cell.text).unwrap();
        body.append_child(&element).unwrap();
    }
    document.render_to_bitmap().unwrap()
}

/// The first and last column of each group of blue pixels that touch, from the
/// left, in the cell of this index.
fn marks(picture: &Bitmap, index: usize) -> Vec<[i64; 2]> {
    let (left, top) = (index % COLUMNS * CELL, index / COLUMNS * CELL);
    let mut blue: Vec<(i64, i64)> = (0..CELL * CELL)
        .map(|at| (at % CELL, at / CELL))
        .filter(|(x, y)| {
            let at = (top + y) * picture.stride() + (left + x) * 4;
            let [r, g, b] = [0, 1, 2].map(|channel| picture.pixels()[at + channel]);
            b >= 200 && r <= 60 && g <= 60
        })
        .map(|(x, y)| (x as i64, y as i64))
        .collect();
    let mut groups = Vec::new();
    while let Some(first) = blue.pop() {
        let (mut open, mut columns) = (vec![first], [first.0; 2]);
        while let Some((x, y)) = open.pop() {
            columns = [columns[0].min(x), columns[1].max(x)];
            blue.retain(|&(other_x, other_y)| {
                let touches = (other_x - x).abs() <= 1 && (other_y - y).abs() <= 1;
                if touches {
                    open.push((other_x, other_y));
                }
                !touches
            });
        }
        groups.push(columns);
    }
    groups.sort_unstable();
    groups
}

const LATIN: &[u8] = include_bytes!("../../div-text/fonts/DejaVuSans.ttf");
const DEVANAGARI: &[u8] = include_bytes!("../../div-text/fonts/NotoSansDevanagari-Regular.ttf");

/// The cells whose marks are not the captured ones, by the given comparison.
fn differences(
    devanagari: bool,
    font: &'static [u8],
    same: impl Fn(&[[i64; 2]], &[[i64; 2]]) -> bool,
) -> (usize, Vec<String>) {
    let cells = cells(devanagari);
    let picture = picture(&cells, font);
    let wrong = cells.iter().enumerate().filter_map(|(index, cell)| {
        let found = marks(&picture, index);
        (!same(&found, &cell.marks))
            .then(|| format!("{:X?}: {found:?}, Chrome {:?}", cell.text, cell.marks))
    });
    (cells.len(), wrong.collect())
}

#[test]
#[cfg_attr(
    not(target_os = "linux"),
    ignore = "linux-oracle: FreeType pixels of the marks, and the fallback fonts of the recording"
)]
fn a_page_has_chromes_marks() {
    let (latin, mut wrong) = differences(false, LATIN, |found, chrome| found == chrome);
    let (devanagari, more) = differences(true, DEVANAGARI, |found, chrome| found == chrome);
    wrong.extend(more);
    assert_eq!(latin + devanagari, 57);
    assert!(
        wrong.is_empty(),
        "{} differ\n{}",
        wrong.len(),
        wrong.join("\n")
    );
}

/// Noto Sans Devanagari has no U+2022, the mark of `filled dot`: another font
/// draws the marks.
#[test]
fn a_font_without_the_mark_has_as_many_marks_as_in_chrome() {
    let (checked, wrong) = differences(true, DEVANAGARI, |found, chrome| {
        found.len() == chrome.len()
    });
    assert_eq!(checked, 11);
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}
