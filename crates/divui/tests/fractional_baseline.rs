//! Text whose box starts at a fraction of a pixel, against pinned Chromium
//! (Linux, LCD text): the baseline goes to the nearest device row in every
//! kind of box. The cases and Chromium's pictures are in
//! tests/fidelity/fixtures/fractional-baseline-v1, captured by
//! tools/qualification/capture_fractional_baseline_oracle.py.
//!
//! `PIXEL_OUT=DIRECTORY` writes Div's pictures.
#![cfg(target_os = "linux")]

use div::typed_style::Color;
use div::{
    Document, Element, EngineOptions, FontAxisRange, FontFaceDescriptor, FontStyleRange,
    RasterConfiguration, ViewportMetrics,
};

const CASES: &str =
    include_str!("../../../tests/fidelity/fixtures/fractional-baseline-v1/cases.txt");
const INTER: &[u8] =
    include_bytes!("../../../tests/fidelity/components/assets/fonts/inter/InterVariable.woff2");
const PICTURES: [(&str, &[u8]); 4] = [
    (
        "1",
        include_bytes!("../../../tests/fidelity/fixtures/fractional-baseline-v1/1.png"),
    ),
    (
        "1.25",
        include_bytes!("../../../tests/fidelity/fixtures/fractional-baseline-v1/1.25.png"),
    ),
    (
        "1.5",
        include_bytes!("../../../tests/fidelity/fixtures/fractional-baseline-v1/1.5.png"),
    ),
    (
        "2",
        include_bytes!("../../../tests/fidelity/fixtures/fractional-baseline-v1/2.png"),
    ),
];
// Rows that are not exact: (scale, case, differing pixels). Owner: fidelity.
//
// - `padded 1.6` at 1x and 1.5x: an inline box with 1.5px of vertical padding.
//   Chromium's ink rows are those of its top edge rounded to a device row, plus
//   the padding; Div rounds the text's own baseline.
// - `flex 14 1.43` at 1.25x and 1.5x, and all 13px rows at 2x: the glyphs
//   differ, by the same number of pixels at a whole offset, so this is not
//   about the baseline. At 2x every ink row is Chromium's.
const GAPS: &[(&str, &str, usize)] = &[
    ("1", "padded 1.6", 642),
    ("1.25", "flex 14 1.43", 2325),
    ("1.5", "flex 14 1.43", 2709),
    ("1.5", "padded 1.6", 371),
    ("2", "block", 3458),
    ("2", "grid", 3458),
    ("2", "flex row", 3458),
    ("2", "flex column", 3458),
    ("2", "flex centred", 3458),
    ("2", "flex 1.55", 3458),
    ("2", "flow root", 3458),
    ("2", "list item", 3458),
    ("2", "list item 1.7", 3458),
    ("2", "padded inline", 3458),
    ("2", "padded 1.6", 3458),
    ("2", "bordered inline", 3458),
];
const WIDTH: f64 = 490.0;
const HEIGHT: f64 = 520.0;

fn child(document: &Document, parent: &Element, tag: &str, style: &str) -> Element {
    let element = Element::create(document, tag).unwrap();
    element.set_attribute("style", style).unwrap();
    parent.append_child(&element).unwrap();
    element
}

/// The names of the cases, and the page.
fn page(scale: f64) -> (Vec<&'static str>, Document) {
    let document = Document::with_options(
        ViewportMetrics::from_logical_size(WIDTH, HEIGHT, scale).unwrap(),
        EngineOptions {
            raster_configuration: RasterConfiguration::chromium_linux_lcd(),
        },
    )
    .unwrap();
    let mut descriptor = FontFaceDescriptor::new("Inter");
    descriptor.style = FontStyleRange::Normal;
    descriptor.weight = FontAxisRange::new(100.0, 900.0);
    document
        .register_font_face(INTER.to_vec(), descriptor)
        .unwrap();
    let body = document.body();
    body.set_background_color(Color::WHITE).unwrap();
    body.set_attribute(
        "style",
        "margin: 0; overflow: hidden; color: black; font-family: 'Inter'; font-size: 13px; \
         line-height: 20px",
    )
    .unwrap();
    let mut offsets: Vec<&str> = Vec::new();
    let mut names = Vec::new();
    for line in CASES.lines().map(str::trim_end) {
        if let Some(list) = line.strip_prefix("offsets:") {
            offsets = list.split_whitespace().collect();
        } else if !line.is_empty() && !line.starts_with('#') {
            let (name, boxes) = line.split_once('|').unwrap();
            for (column, offset) in offsets.iter().enumerate() {
                let place = format!(
                    "position: absolute; left: {}px; top: {}px; width: 70px",
                    column * 70,
                    names.len() * 40
                );
                let mut parent = child(&document, &body, "div", &place);
                child(&document, &parent, "div", &format!("height: {offset}px"));
                for item in boxes.split(" > ").map(str::trim) {
                    let (tag, style) = item.split_once(' ').unwrap_or((item, ""));
                    parent = child(&document, &parent, tag, style);
                }
                parent.append_text_node("Hxgp").unwrap();
            }
            names.push(name.trim());
        }
    }
    (names, document)
}

fn decode(data: &[u8]) -> (usize, Vec<[u8; 3]>) {
    let mut decoder = png::Decoder::new(std::io::Cursor::new(data));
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

fn write(path: &std::path::Path, width: usize, pixels: &[[u8; 3]]) {
    let file = std::io::BufWriter::new(std::fs::File::create(path).unwrap());
    let mut encoder = png::Encoder::new(file, width as u32, (pixels.len() / width) as u32);
    encoder.set_color(png::ColorType::Rgb);
    let mut writer = encoder.write_header().unwrap();
    writer.write_image_data(&pixels.concat()).unwrap();
}

#[test]
fn text_at_fractional_offsets_matches_pinned_chromium() {
    let mut differing = Vec::new();
    for (scale, picture) in PICTURES {
        let factor: f64 = scale.parse().unwrap();
        let (names, document) = page(factor);
        let bitmap = document.render_to_bitmap().unwrap();
        let mut actual = Vec::new();
        for y in 0..bitmap.height() as usize {
            // Premultiplied RGBA, over the page's white.
            for p in bitmap.pixels()[y * bitmap.stride()..][..bitmap.width() as usize * 4].chunks(4)
            {
                let white = 255 - u16::from(p[3]);
                actual.push([p[0], p[1], p[2]].map(|c| (u16::from(c) + white).min(255) as u8));
            }
        }
        let div_width = bitmap.width() as usize;
        if let Some(directory) = std::env::var_os("PIXEL_OUT") {
            write(
                &std::path::Path::new(&directory).join(format!("div-{scale}.png")),
                div_width,
                &actual,
            );
        }
        let (width, expected) = decode(picture);
        assert_eq!(
            (div_width, actual.len()),
            (width, expected.len()),
            "at {scale}x"
        );
        for (row, name) in names.iter().enumerate() {
            let line = |at: usize| (at as f64 * 40.0 * factor).round() as usize * width;
            let span = line(row)..line(row + 1).min(expected.len());
            let count = expected[span.clone()]
                .iter()
                .zip(&actual[span])
                .filter(|(a, b)| a != b)
                .count();
            if count != 0 {
                differing.push((scale, *name, count));
            }
        }
    }
    assert_eq!(
        differing, GAPS,
        "text at fractional offsets changed against pinned Chromium: (scale, case, pixels)"
    );
}
