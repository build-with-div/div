//! SVG `<text>` as charts label their axes, compared with pinned Chromium
//! (Linux, LCD text) at fractions of a pixel in x and in y, at four device
//! scales.
//!
//! The rows are `svg-label-text-v1/cases.txt`; the pictures are Chromium's
//! (`tools/qualification/capture_svg_label_text_oracle.py`). `PIXEL_OUT=DIR`
//! writes Div's pictures there.

#![cfg(target_os = "linux")]

use div::{
    Document, Element, EngineOptions, FontAxisRange, FontFaceDescriptor, FontStyleRange, Namespace,
    RasterConfiguration, ViewportMetrics,
};

const CASES: &str = include_str!("../../../tests/fidelity/fixtures/svg-label-text-v1/cases.txt");
const INTER: &[u8] =
    include_bytes!("../../../tests/fidelity/components/assets/fonts/inter/InterVariable.woff2");
const PICTURES: [(&str, &[u8]); 4] = [
    (
        "1",
        include_bytes!("../../../tests/fidelity/fixtures/svg-label-text-v1/1.png"),
    ),
    (
        "1.25",
        include_bytes!("../../../tests/fidelity/fixtures/svg-label-text-v1/1.25.png"),
    ),
    (
        "1.5",
        include_bytes!("../../../tests/fidelity/fixtures/svg-label-text-v1/1.5.png"),
    ),
    (
        "2",
        include_bytes!("../../../tests/fidelity/fixtures/svg-label-text-v1/2.png"),
    ),
];
const WIDTH: f64 = 480.0;
const HEIGHT: f64 = 400.0;

/// The rows that still differ, with their pixel counts: all of them. The
/// letters have Chromium's places and widths; their antialiasing does not
/// match. At 1x most pixels are a few levels off (at most 62). At the other
/// scales Chromium fits the letters to the device rows and Div does not (at
/// most 218). Document text in the same profile is exact, so the difference
/// is in the strike that `div-paint`'s SVG text asks for.
const GAPS: &[(&str, &str, usize)] = &[
    ("1", "middle 12px", 564),
    ("1", "start 12px", 556),
    ("1", "end 12px", 1052),
    ("1", "middle 10px", 474),
    ("1", "middle 14px", 612),
    ("1", "bold 13px", 840),
    ("1", "half opaque", 456),
    ("1.25", "middle 12px", 1908),
    ("1.25", "start 12px", 1913),
    ("1.25", "end 12px", 2297),
    ("1.25", "middle 10px", 2053),
    ("1.25", "middle 14px", 3572),
    ("1.25", "bold 13px", 2738),
    ("1.25", "half opaque", 1450),
    ("1.5", "middle 12px", 1657),
    ("1.5", "start 12px", 1680),
    ("1.5", "end 12px", 2162),
    ("1.5", "middle 10px", 2724),
    ("1.5", "middle 14px", 3364),
    ("1.5", "bold 13px", 2660),
    ("1.5", "half opaque", 1176),
    ("2", "middle 12px", 4922),
    ("2", "start 12px", 4834),
    ("2", "end 12px", 4906),
    ("2", "middle 10px", 2086),
    ("2", "middle 14px", 5748),
    ("2", "bold 13px", 5496),
    ("2", "half opaque", 4072),
];

fn svg(document: &Document, parent: &Element, name: &str, attributes: &[(&str, &str)]) -> Element {
    let element = Element::create_ns(document, Namespace::Svg, name).unwrap();
    for (name, value) in attributes {
        element.set_attribute(name, value).unwrap();
    }
    parent.append_child(&element).unwrap();
    element
}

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
    body.set_attribute("style", "margin: 0; overflow: hidden; background: white")
        .unwrap();
    let (width, height) = (WIDTH.to_string(), HEIGHT.to_string());
    let root = svg(
        &document,
        &body,
        "svg",
        &[
            ("width", &width),
            ("height", &height),
            ("style", "display: block; font-family: 'Inter'"),
        ],
    );
    let mut offsets: Vec<f64> = Vec::new();
    let mut names = Vec::new();
    for line in CASES.lines().map(str::trim_end) {
        if let Some(list) = line.strip_prefix("offsets:") {
            offsets = list
                .split_whitespace()
                .map(|offset| offset.parse().unwrap())
                .collect();
        } else if !line.is_empty() && !line.starts_with('#') {
            let (name, attributes) = line.split_once('|').unwrap();
            let attributes: Vec<(&str, &str)> = attributes
                .split_whitespace()
                .map(|attribute| {
                    let (name, value) = attribute.split_once('=').unwrap();
                    (name, value.trim_matches('"'))
                })
                .collect();
            for (column, offset) in offsets.iter().enumerate() {
                let x = (30 + column * 58) as f64;
                let y = (18 + names.len() * 50) as f64;
                for (x, y, label) in [(x + offset, y, "Feb"), (x, y + 22.0 + offset, "May")] {
                    let (x, y) = (x.to_string(), y.to_string());
                    let mut place = vec![("x", x.as_str()), ("y", y.as_str())];
                    place.extend(&attributes);
                    svg(&document, &root, "text", &place)
                        .append_text_node(label)
                        .unwrap();
                }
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

#[test]
fn svg_labels_match_pinned_chromium() {
    let mut differing = Vec::new();
    for (scale, picture) in PICTURES {
        let factor: f64 = scale.parse().unwrap();
        let (names, document) = page(factor);
        let png = document.render_to_png_buffer().unwrap();
        if let Some(directory) = std::env::var_os("PIXEL_OUT") {
            let path = std::path::Path::new(&directory).join(format!("div-{scale}.png"));
            std::fs::write(path, &png).unwrap();
        }
        let (div_width, actual) = decode(&png);
        let (width, expected) = decode(picture);
        assert_eq!(
            (div_width, actual.len()),
            (width, expected.len()),
            "at {scale}x"
        );
        for (row, name) in names.iter().enumerate() {
            let line = |at: usize| (at as f64 * 50.0 * factor).round() as usize * width;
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
        "SVG labels changed against pinned Chromium: (scale, row, pixels)"
    );
}
