//! The everyday-css-paint-v1 oracle: gradients, background layers, borders,
//! shadows, transforms, filters, blending, clips and colours written as CSS
//! text draw what pinned Chromium 147 draws.
//!
//! `tools/qualification/capture_everyday_css_paint_oracle.py` recorded the
//! frames. Every tree is built from `style` attributes through the public
//! API and compared pixel for pixel. A frame that differs is listed in
//! `div-gaps.json` with its number of pixels, its largest channel difference
//! and the reason; the test fails when that list is out of date in either
//! direction.
#![cfg(feature = "testing")]

use std::collections::BTreeMap;

use div::{Document, Element};

const FIXTURE: &str = "../../tests/fidelity/fixtures/everyday-css-paint-v1";
const WIDTH: usize = 160;
const HEIGHT: usize = 120;

fn build(document: &Document, parent: &Element, node: &serde_json::Value) {
    let element = Element::create(document, "div").unwrap();
    let style = node[0].as_str().unwrap();
    element.set_attribute("style", style).unwrap();
    parent.append_child(&element).unwrap();
    for child in node[1].as_array().unwrap() {
        build(document, &element, child);
    }
}

fn frame(tree: &serde_json::Value) -> Vec<u8> {
    let document = Document::new(640, 360).unwrap();
    let body = document.body();
    body.set_attribute("style", "margin: 0").unwrap();
    document
        .document_element()
        .set_attribute("style", "background: white")
        .unwrap();
    for node in tree.as_array().unwrap() {
        build(&document, &body, node);
    }
    let bitmap = document.render_to_bitmap().unwrap();
    let mut pixels = Vec::with_capacity(WIDTH * HEIGHT * 4);
    for row in 0..HEIGHT {
        let start = row * 640 * 4;
        pixels.extend_from_slice(&bitmap.pixels()[start..start + WIDTH * 4]);
    }
    pixels
}

fn decode(path: &std::path::Path) -> Vec<u8> {
    let decoder = png::Decoder::new(std::io::BufReader::new(std::fs::File::open(path).unwrap()));
    let mut reader = decoder.read_info().unwrap();
    let mut data = vec![0; reader.output_buffer_size().expect("a small frame")];
    let info = reader.next_frame(&mut data).unwrap();
    assert_eq!((info.width, info.height), (WIDTH as u32, HEIGHT as u32));
    match info.color_type {
        png::ColorType::Rgba => data,
        png::ColorType::Rgb => data
            .chunks_exact(3)
            .flat_map(|p| [p[0], p[1], p[2], 255])
            .collect(),
        other => panic!("{other:?}"),
    }
}

fn encode(path: &std::path::Path, pixels: &[u8]) {
    let file = std::fs::File::create(path).unwrap();
    let mut encoder = png::Encoder::new(file, WIDTH as u32, HEIGHT as u32);
    encoder.set_color(png::ColorType::Rgba);
    encoder.set_depth(png::BitDepth::Eight);
    let mut writer = encoder.write_header().unwrap();
    writer.write_image_data(pixels).unwrap();
}

#[test]
fn everyday_effects_draw_what_chromium_draws() {
    let root = std::path::Path::new(FIXTURE);
    let read = |name: &str| -> serde_json::Value {
        serde_json::from_str(&std::fs::read_to_string(root.join(name)).unwrap()).unwrap()
    };
    let cases = read("cases.json");
    let gaps = read("div-gaps.json");
    let keep = std::env::var_os("DIV_KEEP_FRAMES").map(std::path::PathBuf::from);
    let mut found = BTreeMap::new();
    for (name, tree) in cases.as_object().unwrap() {
        let ours = frame(tree);
        let theirs = decode(&root.join("chromium-linux").join(format!("{name}.png")));
        let (mut count, mut largest) = (0u64, 0u8);
        for (a, b) in ours.chunks_exact(4).zip(theirs.chunks_exact(4)) {
            let difference = a.iter().zip(b).map(|(a, b)| a.abs_diff(*b)).max().unwrap();
            count += u64::from(difference > 0);
            largest = largest.max(difference);
        }
        if count > 0 {
            println!("frame\t{name}\t{count}\t{largest}");
            found.insert(name.clone(), (count, u64::from(largest)));
        }
        if let Some(keep) = &keep {
            encode(&keep.join(format!("{name}.png")), &ours);
        }
    }
    let mut listed = BTreeMap::new();
    for gap in gaps.as_array().unwrap() {
        assert!(!gap["reason"].as_str().unwrap().is_empty());
        // `windows` has the numbers that are others on Windows.
        let windows = gap["windows"].as_object().filter(|_| cfg!(windows));
        let frames = gap["frames"].as_object().unwrap();
        for (name, numbers) in frames.iter().chain(windows.into_iter().flatten()) {
            let numbers = (numbers[0].as_u64().unwrap(), numbers[1].as_u64().unwrap());
            listed.insert(name.clone(), numbers);
        }
    }
    assert_eq!(found, listed);
}
