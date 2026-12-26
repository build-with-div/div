//! An outline that reaches the next box, against pinned Chromium: in a block
//! parent it stays on top; flex and grid items paint one after the other as
//! units (CSS Flexbox 1, 4.3 and CSS Grid 2, 4), so the next item covers it.
//! The cases and Chromium's picture are in
//! tests/fidelity/fixtures/item-outline-v1, captured by
//! tools/qualification/capture_item_outline_oracle.py.

#![cfg(feature = "testing")]

use div::{Document, Element, ViewportMetrics};

const CASES: &str = include_str!("../../../tests/fidelity/fixtures/item-outline-v1/cases.txt");
const PICTURE: &[u8] = include_bytes!("../../../tests/fidelity/fixtures/item-outline-v1/1.png");

fn child(document: &Document, parent: &Element, style: &str) -> Element {
    let element = Element::create(document, "div").unwrap();
    element.set_attribute("style", style).unwrap();
    parent.append_child(&element).unwrap();
    element
}

fn chromium() -> (usize, Vec<[u8; 3]>) {
    let mut decoder = png::Decoder::new(std::io::Cursor::new(PICTURE));
    decoder.set_transformations(png::Transformations::normalize_to_color8());
    let mut reader = decoder.read_info().unwrap();
    let mut buffer = vec![0; reader.output_buffer_size().unwrap()];
    let info = reader.next_frame(&mut buffer).unwrap();
    let pixels = buffer[..info.buffer_size()]
        .chunks(info.color_type.samples())
        .map(|p| [p[0], p[1], p[2]])
        .collect();
    (info.width as usize, pixels)
}

#[test]
fn the_next_item_covers_an_outline_like_chromium() {
    let document = Document::with_viewport_metrics(
        ViewportMetrics::from_logical_size(450.0, 240.0, 1.0).unwrap(),
    )
    .unwrap();
    let body = document.body();
    body.set_attribute("style", "margin: 0; overflow: hidden; background: white")
        .unwrap();
    let mut names = Vec::new();
    for line in CASES.lines() {
        if line.trim().is_empty() || line.starts_with('#') {
            continue;
        }
        let fields: Vec<&str> = line.split('|').map(str::trim).collect();
        let (left, top) = (names.len() % 5 * 90 + 10, names.len() / 5 * 80 + 10);
        let place = format!("position: absolute; left: {left}px; top: {top}px; ");
        let parent = child(&document, &body, &(place + fields[1]));
        let first = "width: 24px; height: 24px; background: #cccccc; outline: 2px solid #0000ff; ";
        child(&document, &parent, &(first.to_owned() + fields[2]));
        let second = "width: 24px; height: 24px; background: #222222; ";
        child(&document, &parent, &(second.to_owned() + fields[3]));
        names.push(fields[0]);
    }

    let (width, expected) = chromium();
    let bitmap = document.render_to_bitmap().unwrap();
    assert_eq!(bitmap.width() as usize, width);
    let mut differing = vec![0; names.len()];
    for (index, expected) in expected.iter().enumerate() {
        let (x, y) = (index % width, index / width);
        let ours = &bitmap.pixels()[y * bitmap.stride() + x * 4..][..3];
        if ours != expected {
            let case = y / 80 * 5 + x / 90;
            differing[case] += 1;
        }
    }
    let differing: Vec<_> = names
        .iter()
        .zip(differing)
        .filter(|(_, n)| *n != 0)
        .collect();
    assert!(differing.is_empty(), "(case, pixels): {differing:#?}");
}
