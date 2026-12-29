//! The glyph pixels of text in HTML and in SVG against pinned Chromium 147.
//!
//! The rows are the `.txt` files of `tests/fidelity/fixtures/text-raster-v1`:
//! web fonts (Inter, Geist, Geist Mono) and, on Linux, system fonts (DejaVu),
//! over sizes, weights, fractions of a pixel, device scales and transforms.
//! `tools/qualification/capture_text_raster_oracle.py` captures them. Every
//! pixel of every row is compared; a row that differs is listed in `GAPS`
//! with its count, so any change, better or worse, fails. `PIXEL_OUT=DIR`
//! writes Div's pictures there.
#![cfg(any(target_os = "linux", windows))]

#[path = "support/recorded_fonts.rs"]
mod recorded_fonts;

use div::{
    Document, Element, EngineOptions, FontAxisRange, FontFaceDescriptor, FontStyleRange, Namespace,
    RasterConfiguration, ViewportMetrics,
};

const FIXTURE: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../tests/fidelity/fixtures/text-raster-v1"
);
const WEB_FONTS: [(&str, &[u8]); 3] = [
    (
        "Inter",
        include_bytes!("../../../tests/fidelity/components/assets/fonts/inter/InterVariable.woff2"),
    ),
    (
        "Geist",
        include_bytes!(
            "../../../tests/fidelity/components/assets/fonts/geist/Geist-Variable.woff2"
        ),
    ),
    (
        "Geist Mono",
        include_bytes!(
            "../../../tests/fidelity/components/assets/fonts/geist/GeistMono-Variable.woff2"
        ),
    ),
];

/// A row that differs: page, scale, row index and pixels.
type Difference = (String, &'static str, usize, usize);

struct Sheet<'a> {
    width: f64,
    row: f64,
    rows: Vec<Vec<&'a str>>,
}

fn sheet(text: &str) -> Sheet<'_> {
    let mut lines = text
        .lines()
        .filter(|line| !line.trim().is_empty() && !line.starts_with('#'));
    let mut size = lines.next().unwrap().split_whitespace().skip(1);
    Sheet {
        width: size.next().unwrap().parse().unwrap(),
        row: size.next().unwrap().parse().unwrap(),
        rows: lines
            .map(|line| line.splitn(6, '|').map(str::trim).collect())
            .collect(),
    }
}

fn frame(sheet: &Sheet, configuration: RasterConfiguration, scale: f64) -> Vec<u8> {
    let height = sheet.row * sheet.rows.len() as f64;
    let document = Document::with_options(
        ViewportMetrics::from_logical_size(sheet.width, height, scale).unwrap(),
        EngineOptions {
            raster_configuration: configuration,
        },
    )
    .unwrap();
    for (family, data) in WEB_FONTS {
        if sheet.rows.iter().any(|row| row[1] == family) {
            let mut descriptor = FontFaceDescriptor::new(family);
            descriptor.style = FontStyleRange::Normal;
            descriptor.weight = FontAxisRange::new(100.0, 900.0);
            document.register_font_face(data, descriptor).unwrap();
        }
    }
    let body = document.body();
    body.set_attribute(
        "style",
        "margin: 0; overflow: hidden; background: white; color: black",
    )
    .unwrap();
    for (index, row) in sheet.rows.iter().enumerate() {
        let [element, family, css, x, y, text] = row[..] else {
            panic!("{row:?}");
        };
        let top = index as f64 * sheet.row;
        if element == "div" {
            let line = Element::create(&document, "div").unwrap();
            line.set_attribute(
                "style",
                &format!(
                    "position:absolute;left:{x}px;top:{}px;line-height:{}px;white-space:pre;\
                     font-family:'{family}';{css}",
                    top + y.parse::<f64>().unwrap(),
                    sheet.row
                ),
            )
            .unwrap();
            line.set_text(text).unwrap();
            body.append_child(&line).unwrap();
        } else {
            let svg = Element::create_ns(&document, Namespace::Svg, "svg").unwrap();
            svg.set_attribute("width", &sheet.width.to_string())
                .unwrap();
            svg.set_attribute("height", &sheet.row.to_string()).unwrap();
            svg.set_attribute("style", &format!("position:absolute;left:0;top:{top}px"))
                .unwrap();
            let line = Element::create_ns(&document, Namespace::Svg, "text").unwrap();
            line.set_attribute("x", x).unwrap();
            line.set_attribute("y", y).unwrap();
            line.set_attribute("style", &format!("font-family:'{family}';{css}"))
                .unwrap();
            line.append_text_node(text).unwrap();
            svg.append_child(&line).unwrap();
            body.append_child(&svg).unwrap();
        }
    }
    document.render_to_png_buffer().unwrap()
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

/// The rows of `page` that differ from the picture `picture`.
fn differences(
    page: &str,
    picture: &str,
    scale: &'static str,
    configuration: RasterConfiguration,
) -> Vec<Difference> {
    let text = std::fs::read_to_string(format!("{FIXTURE}/{page}.txt")).unwrap();
    let sheet = sheet(&text);
    let factor: f64 = scale.parse().unwrap();
    let png = frame(&sheet, configuration, factor);
    let platform = std::env::consts::OS;
    if let Some(directory) = std::env::var_os("PIXEL_OUT") {
        let path = std::path::Path::new(&directory).join(
            if configuration == RasterConfiguration::default() {
                format!("default-{picture}-{scale}.png")
            } else {
                format!("{picture}-{scale}.png")
            },
        );
        std::fs::write(path, &png).unwrap();
    }
    let (div_width, actual) = decode(&png);
    let expected = std::fs::read(format!("{FIXTURE}/{platform}/{picture}-{scale}.png")).unwrap();
    let (width, expected) = decode(&expected);
    assert_eq!(
        (div_width, actual.len()),
        (width, expected.len()),
        "the size of {picture} at {scale}x"
    );
    let line = |row: usize| (row as f64 * sheet.row * factor).round() as usize * width;
    (0..sheet.rows.len())
        .filter_map(|row| {
            let span = line(row)..line(row + 1).min(expected.len());
            let count = expected[span.clone()]
                .iter()
                .zip(&actual[span])
                .filter(|(a, b)| a != b)
                .count();
            (count != 0).then(|| (picture.to_string(), scale, row, count))
        })
        .collect()
}

#[cfg(target_os = "linux")]
#[path = "support/arm_freetype.rs"]
mod arm_freetype;

fn check(found: Vec<Difference>, gaps: &[(&str, &str, usize, usize)]) {
    let found: Vec<_> = found
        .iter()
        .map(|(picture, scale, row, count)| (picture.as_str(), *scale, *row, *count))
        .collect();
    #[cfg(target_os = "linux")]
    if cfg!(target_arch = "aarch64") && freetype_version() == [2, 13, 2] {
        arm_freetype::check(&found, gaps, gaps == SETTINGS_GAPS);
        return;
    }
    assert_eq!(
        found,
        gaps,
        "text differs from pinned Chromium: (picture, scale, row, pixels){}",
        freetype_note()
    );
}

/// Skia draws a system font with the machine's FreeType, where Chromium
/// brings its own. (A web font does not use it.) The rows were checked with
/// FreeType 2.14.2; this says so where a comparison failed with another one,
/// which can be the reason and need not be.
#[cfg(target_os = "linux")]
fn freetype_version() -> [i32; 3] {
    use std::ffi::{c_int, c_void};
    #[link(name = "freetype")]
    extern "C" {
        fn FT_Init_FreeType(library: *mut *mut c_void) -> c_int;
        fn FT_Library_Version(
            library: *mut c_void,
            major: *mut c_int,
            minor: *mut c_int,
            patch: *mut c_int,
        );
        fn FT_Done_FreeType(library: *mut c_void) -> c_int;
    }
    let mut library = std::ptr::null_mut();
    let mut version = [0; 3];
    let [major, minor, patch] = &mut version;
    // SAFETY: FreeType's documented calls, on a library this function makes
    // and ends, with pointers to live integers.
    unsafe {
        assert_eq!(FT_Init_FreeType(&mut library), 0);
        FT_Library_Version(library, major, minor, patch);
        FT_Done_FreeType(library);
    }
    version
}

#[cfg(target_os = "linux")]
fn freetype_note() -> String {
    let version = freetype_version();
    if version == [2, 14, 2] {
        return String::new();
    }
    let [major, minor, patch] = version;
    format!(
        "\nThis machine's FreeType is {major}.{minor}.{patch}, and it draws the system fonts \
         here. The rows were checked with FreeType 2.14.2 (package libfreetype6 of Ubuntu \
         26.04): try that one, by LD_LIBRARY_PATH, before you look for another cause."
    )
}

#[cfg(not(target_os = "linux"))]
fn freetype_note() -> String {
    String::new()
}

/// Rows 8 and 17 of `transform` are turned by 5 degrees: small differences of
/// level. Row 78 of `web` has half opacity: one pixel, 5 of 255.
#[cfg(target_os = "linux")]
const GAPS: &[(&str, &str, usize, usize)] = &[
    ("web", "1", 78, 1),
    ("transform", "1", 8, 130),
    ("transform", "1", 17, 146),
    ("transform", "1.25", 8, 168),
    ("transform", "1.25", 17, 225),
    ("transform", "2", 8, 547),
    ("transform", "2", 17, 210),
];
#[cfg(windows)]
const GAPS: &[(&str, &str, usize, usize)] = &[];

#[test]
fn text_has_the_pixels_of_pinned_chromium() {
    let (configuration, pages): (_, &[(&str, &[&str])]) = if cfg!(windows) {
        (
            RasterConfiguration::chromium_windows_lcd(),
            &[
                ("web", &["1", "1.25", "1.5", "2"]),
                ("transform", &["1", "1.25", "2"]),
            ],
        )
    } else {
        (
            RasterConfiguration::chromium_linux_lcd(),
            &[
                ("web", &["1", "1.25", "1.5", "2"]),
                ("system", &["1", "1.25", "1.5", "2"]),
                ("transform", &["1", "1.25", "2"]),
            ],
        )
    };
    let mut found = Vec::new();
    for (page, scales) in pages {
        for scale in *scales {
            found.extend(differences(page, page, scale, configuration));
        }
    }
    check(found, GAPS);
}

/// What Chromium draws under other Fontconfig settings than the census's.
#[cfg(target_os = "linux")]
#[test]
fn text_follows_the_settings_of_fontconfig_as_in_pinned_chromium() {
    use div::{RasterPixelGeometry as Geometry, TextEdging, TextHinting};
    let lcd = RasterConfiguration::chromium_linux_lcd();
    let all = |mut configuration: RasterConfiguration,
               change: &dyn Fn(&mut div::TextRasterConfiguration)| {
        change(&mut configuration.author_text);
        configuration.native_text = configuration.author_text;
        configuration.embedded_text = configuration.author_text;
        configuration
    };
    let hinted = |hinting| all(lcd, &|text| text.hinting = hinting);
    let ordered = |pixel_geometry| {
        let mut configuration = lcd;
        configuration.pixel_geometry = pixel_geometry;
        configuration
    };
    let gray = |hinting| {
        all(ordered(Geometry::Unknown), &|text| {
            text.edging = TextEdging::AntiAlias;
            text.hinting = hinting;
        })
    };
    let settings = [
        ("grayscale", gray(TextHinting::Slight)),
        ("no-order", gray(TextHinting::Slight)),
        ("no-rules", gray(TextHinting::Full)),
        ("no-hinting", hinted(TextHinting::None)),
        ("medium-hinting", hinted(TextHinting::Normal)),
        ("full-hinting", hinted(TextHinting::Full)),
        (
            "autohint",
            all(hinted(TextHinting::Normal), &|text| {
                text.force_autohint = true
            }),
        ),
        ("bgr", ordered(Geometry::BgrHorizontal)),
        ("vertical-rgb", ordered(Geometry::RgbVertical)),
        ("vertical-bgr", ordered(Geometry::BgrVertical)),
        (
            "aliased",
            all(RasterConfiguration::chromium_linux_monochrome(), &|_| ()),
        ),
    ];
    let mut found = Vec::new();
    for (name, configuration) in settings {
        for scale in ["1", "1.5"] {
            found.extend(differences(
                "settings",
                &format!("settings-{name}"),
                scale,
                configuration,
            ));
        }
    }
    check(found, SETTINGS_GAPS);
}

/// - Full hinting (`no-rules` has it too): Inter's kerned pairs end a pixel
///   apart at 1x.
/// - Aliased: Div's aliased text follows the profile the web tests were
///   captured with, which aliases only its own faces.
#[cfg(target_os = "linux")]
const SETTINGS_GAPS: &[(&str, &str, usize, usize)] = &[
    ("settings-no-rules", "1", 0, 178),
    ("settings-no-rules", "1", 1, 244),
    ("settings-no-rules", "1", 2, 290),
    ("settings-full-hinting", "1", 0, 220),
    ("settings-full-hinting", "1", 1, 279),
    ("settings-full-hinting", "1", 2, 383),
    ("settings-aliased", "1", 0, 652),
    ("settings-aliased", "1", 1, 814),
    ("settings-aliased", "1", 2, 1113),
    ("settings-aliased", "1", 3, 642),
    ("settings-aliased", "1", 4, 867),
    ("settings-aliased", "1", 5, 1204),
    ("settings-aliased", "1", 6, 8),
    ("settings-aliased", "1", 7, 5),
    ("settings-aliased", "1", 8, 14),
    ("settings-aliased", "1", 9, 727),
    ("settings-aliased", "1", 10, 842),
    ("settings-aliased", "1", 11, 1225),
    ("settings-aliased", "1.5", 0, 1136),
    ("settings-aliased", "1.5", 1, 1742),
    ("settings-aliased", "1.5", 2, 1717),
    ("settings-aliased", "1.5", 3, 1204),
    ("settings-aliased", "1.5", 4, 1681),
    ("settings-aliased", "1.5", 5, 2024),
    ("settings-aliased", "1.5", 6, 14),
    ("settings-aliased", "1.5", 7, 11),
    ("settings-aliased", "1.5", 8, 39),
    ("settings-aliased", "1.5", 9, 1350),
    ("settings-aliased", "1.5", 10, 1514),
    ("settings-aliased", "1.5", 11, 2256),
];

/// Why a picture of a headless document does not match a browser's: the
/// default configuration is grayscale. Its black text is what Chromium draws
/// where Fontconfig names no order of subpixels; against LCD text every row
/// differs.
#[cfg(target_os = "linux")]
#[test]
fn the_default_configuration_is_the_grayscale_text_of_chromium() {
    let default = RasterConfiguration::default();
    assert_eq!(
        differences("settings", "settings-grayscale", "1", default),
        []
    );
    let text = std::fs::read_to_string(format!("{FIXTURE}/web.txt")).unwrap();
    assert_eq!(
        differences("web", "web", "1", default).len(),
        sheet(&text).rows.len()
    );
    assert_eq!(
        RasterConfiguration::chromium(),
        RasterConfiguration::chromium_linux_lcd()
    );
}

/// The heights and baselines of lines in Windows' fonts and in web fonts, at
/// `line-height: normal` and beside a strut of another font.
#[cfg(windows)]
#[test]
fn lines_have_the_metrics_of_pinned_chromium() {
    let text = std::fs::read_to_string(format!("{FIXTURE}/metrics.txt")).unwrap();
    let rows: Vec<Vec<&str>> = text
        .lines()
        .filter(|line| !line.trim().is_empty() && !line.starts_with('#'))
        .map(|line| line.split('|').map(str::trim).collect())
        .filter(|row: &Vec<&str>| ["web", "windows"].contains(&row[0]))
        .collect();
    let strut = rows.iter().find(|row| row[0] == "windows").unwrap()[1];
    let expected: serde_json::Value = serde_json::from_str(
        &std::fs::read_to_string(format!("{FIXTURE}/windows/metrics.json")).unwrap(),
    )
    .unwrap();
    let mut found = Vec::new();
    for scale in ["1", "1.25", "1.5", "2"] {
        let document = Document::with_options(
            ViewportMetrics::from_logical_size(800.0, 600.0, scale.parse().unwrap()).unwrap(),
            EngineOptions {
                raster_configuration: RasterConfiguration::chromium(),
            },
        )
        .unwrap();
        for (family, data) in WEB_FONTS {
            let mut descriptor = FontFaceDescriptor::new(family);
            descriptor.style = FontStyleRange::Normal;
            descriptor.weight = FontAxisRange::new(100.0, 900.0);
            document.register_font_face(data, descriptor).unwrap();
        }
        let add = |parent: &Element, tag: &str, style: &str, text: &str| {
            let element = Element::create(&document, tag).unwrap();
            element.set_attribute("style", style).unwrap();
            if !text.is_empty() {
                element.set_text(text).unwrap();
            }
            parent.append_child(&element).unwrap();
            element
        };
        let body = document.body();
        body.set_attribute("style", "margin: 0").unwrap();
        let lines: Vec<[Element; 4]> = rows
            .iter()
            .map(|row| {
                // A generic family is a keyword, not a name in quotes.
                let generic = ["monospace", "sans-serif", "serif", "system-ui"].contains(&row[1]);
                let quote = if generic { "" } else { "'" };
                let font =
                    |line: &str| format!("font:{}px/{line} {quote}{}{quote}", row[2], row[1]);
                let plain = add(&body, "div", &font("normal"), "");
                let content = add(&plain, "span", "", "Hg");
                let mark = add(&plain, "b", "display:inline-block;width:1px;height:0", "");
                let mixed = add(&body, "div", &format!("font:15px/20px '{strut}'"), "");
                add(&mixed, "span", &font("20px"), "Hg");
                [content, mark, plain, mixed]
            })
            .collect();
        for (index, line) in lines.iter().enumerate() {
            let [content, mark, plain, mixed] = line
                .each_ref()
                .map(|element| element.bounding_rect().unwrap().unwrap());
            let actual = [
                content.height,
                mark.y + mark.height - content.y,
                plain.height,
                mixed.height,
            ]
            .map(|value| (f64::from(value) * 1000.0).round() / 1000.0);
            let expected: Vec<f64> = expected[scale][index]
                .as_array()
                .unwrap()
                .iter()
                .map(|value| value.as_f64().unwrap())
                .collect();
            if actual[..] != expected[..] {
                found.push(format!(
                    "{scale}x {} {}px: {actual:?}, Chromium {expected:?}",
                    rows[index][1], rows[index][2]
                ));
            }
        }
    }
    assert!(found.is_empty(), "{}", found.join("\n"));
}
