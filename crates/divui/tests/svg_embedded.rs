//! Pictures (`image`) and HTML (`foreignObject`) inside inline SVG, compared
//! with pinned Chromium (Linux) at three device scales: the pixels, the boxes,
//! what a pointer hits and the events of the pictures.
//!
//! The cases are `svg-embedded-v1/cases.json`; the pictures are Chromium's
//! (`tools/qualification/capture_svg_embedded_oracle.py`).
//! The `beside-*` cases are the HTML of `html-*` without an `svg` around it:
//! Chromium paints both the same.
//! `PIXEL_OUT=DIR` writes Div's pictures there.

use div::{
    AttributeNamespace, Document, Element, EngineOptions, Event, FontFaceDescriptor, HeadlessApp,
    ListenerHandle, Namespace, RasterConfiguration, ViewportMetrics,
};
use div_style::stylesheet::StyleSheet;
use serde_json::{json, Value};
use std::cell::RefCell;
use std::collections::BTreeMap;
use std::path::PathBuf;
use std::rc::Rc;

const AHEM: &[u8] = include_bytes!("../../div-text/fonts/Ahem.ttf");
const SCALES: [&str; 3] = ["1", "1.25", "2"];

/// What differs in pixels: case, scale, count. Div paints HTML in an `svg` and
/// beside it the same, as Chromium does, so the differences of text are those
/// of text in general: at 1.25 the letters have half a row more at the bottom
/// (12.5 device pixels), and the ones at a fraction of a pixel another
/// position. A `button` in a line is one device pixel lower at 1.25; not known:
/// whether beside an `svg` too.
const PIXEL_GAPS: &[(&str, &str, usize)] = &[
    ("beside-fraction", "1", 40),
    ("html-fraction", "1", 40),
    // Div draws a broken picture's sign itself.
    ("image-broken", "1", 1382),
    // One level, in a turned picture.
    ("image-turned", "1", 162),
    ("beside-fraction", "1.25", 26),
    ("beside-plain", "1.25", 53),
    ("beside-text-lines", "1.25", 240),
    ("html-buttons", "1.25", 148),
    ("html-fraction", "1.25", 26),
    // One row of a stretched `img`, exactly between two rows of the file; at
    // most 16 levels.
    ("html-img", "1.25", 75),
    // Letters that a `viewBox` enlarges are one row higher.
    ("html-in-view-box", "1.25", 104),
    ("html-plain", "1.25", 53),
    ("html-text-lines", "1.25", 240),
    ("image-broken", "1.25", 2152),
    // A pattern's tile of 37.5 device pixels; at most 8 levels.
    ("image-pattern", "1.25", 901),
    ("image-turned", "1.25", 201),
    ("html-img", "2", 60),
    ("image-broken", "2", 5320),
    ("image-turned", "2", 316),
];

/// What else differs: the start of each message. Div's side is in the message
/// of a failure, and is no evidence of what Chromium does.
const OTHER_GAPS: &[&str] = &[
    // A shape with no size counts in the box of the group around it.
    "boxes-empty: box of h",
    // Chromium takes no pointer where it paints HTML under a `clip-path`; Div
    // takes one wherever it paints.
    "html-clipped: hits at y=35",
    "html-clipped: hits at y=45",
    "html-clipped: hits at y=55",
    "html-clipped: hits at y=65",
    "html-clipped: hits at y=75",
    // Text that is taller than its line takes no pointer outside the line.
    "html-inherits: hits at y=35",
    // One point, less than a pixel outside the turned box.
    "html-turned: hits at y=65",
];

/// The cases with text, whose glyph edges are only the same on Linux.
const TEXT: &[&str] = &[
    "html-plain",
    "html-text-lines",
    "html-in-view-box",
    "html-fraction",
    "html-inherits",
    "beside-plain",
    "beside-text-lines",
    "beside-fraction",
];

fn fixture(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../tests/fidelity/fixtures/svg-embedded-v1")
        .join(name)
}

fn read_json(name: &str) -> Value {
    serde_json::from_slice(&std::fs::read(fixture(name)).unwrap()).unwrap()
}

struct Page {
    app: HeadlessApp,
    document: Document,
    listeners: Vec<ListenerHandle>,
    /// The elements with an `id`, in the order of the markup.
    named: Vec<(String, Element)>,
    events: Rc<RefCell<BTreeMap<String, String>>>,
}

impl Page {
    fn new(cases: &Value, case: &str, scale: f64) -> Self {
        let size = |index: usize| cases["viewport"][index].as_f64().unwrap();
        let app = HeadlessApp::with_options(
            ViewportMetrics::from_logical_size(size(0), size(1), scale).unwrap(),
            EngineOptions {
                raster_configuration: RasterConfiguration::chromium_linux_lcd(),
            },
        )
        .unwrap();
        let document = app.document().clone();
        document
            .set_resource_provider(|name| std::fs::read(fixture(name.trim_start_matches('/'))).ok())
            .unwrap();
        document
            .register_font_face(AHEM.to_vec(), FontFaceDescriptor::new("Ahem"))
            .unwrap();
        document
            .adopt_stylesheet(&StyleSheet::parse(cases["style"].as_str().unwrap()).unwrap())
            .unwrap();
        let mut page = Self {
            app,
            document,
            listeners: Vec::new(),
            named: Vec::new(),
            events: Rc::default(),
        };
        page.append(cases["cases"][case].as_str().unwrap());
        // The pictures load, and the page is laid out with them.
        for _ in 0..3 {
            page.app.run_until_idle().unwrap();
            page.document.dispatch_pending_events().unwrap();
            page.document.render_to_bitmap().unwrap();
        }
        page
    }

    /// Append the elements of a case to the body. Attributes are in double
    /// quotes; what is in a `foreignObject` is HTML until the next `svg`.
    fn append(&mut self, markup: &str) {
        let mut open = vec![(self.document.body(), Namespace::Html)];
        for chunk in markup.split('<').skip(1) {
            let (tag, text) = chunk.split_once('>').unwrap();
            if tag.starts_with('/') {
                open.pop();
            } else {
                let (tag, empty) = match tag.strip_suffix('/') {
                    Some(tag) => (tag, true),
                    None => (tag, false),
                };
                let (name, mut rest) = tag.split_once(' ').unwrap_or((tag, ""));
                let (parent, outer) = open.last().unwrap().clone();
                let namespace = if name == "svg" { Namespace::Svg } else { outer };
                let element = Element::create_ns(&self.document, namespace, name).unwrap();
                if name == "image" {
                    let id = rest
                        .split_once("id=\"")
                        .map(|(_, id)| id.split('"').next().unwrap().to_owned());
                    if let Some(id) = id {
                        for kind in ["load", "error"] {
                            let (events, id) = (self.events.clone(), id.clone());
                            let listener = element.on(kind, move |_: &Event| {
                                events.borrow_mut().insert(id.clone(), kind.to_owned());
                            });
                            self.listeners.push(listener.unwrap());
                        }
                    }
                }
                while !rest.trim_start().is_empty() {
                    let (name, after) = rest.trim_start().split_once("=\"").unwrap();
                    let (value, after) = after.split_once('"').unwrap();
                    if name == "xlink:href" {
                        element
                            .set_attribute_ns(AttributeNamespace::XLink, name, value)
                            .unwrap();
                    } else {
                        element.set_attribute(name, value).unwrap();
                    }
                    if name == "id" {
                        self.named.push((value.to_owned(), element.clone()));
                    }
                    rest = after;
                }
                parent.append_child(&element).unwrap();
                if !empty {
                    let inside = if name == "foreignObject" {
                        Namespace::Html
                    } else {
                        namespace
                    };
                    open.push((element, inside));
                }
            }
            if !text.is_empty() {
                open.last().unwrap().0.append_text_node(text).unwrap();
            }
        }
    }

    fn id_of(&self, element: Option<Element>) -> String {
        let mut current = element;
        while let Some(element) = current {
            if let Some(id) = element.get_attribute("id").unwrap() {
                return id;
            }
            current = element.parent().unwrap();
        }
        String::new()
    }
}

fn decode(data: &[u8]) -> (u32, u32, Vec<[u8; 3]>) {
    let mut decoder = png::Decoder::new(std::io::Cursor::new(data));
    decoder.set_transformations(png::Transformations::normalize_to_color8());
    let mut reader = decoder.read_info().unwrap();
    let mut buffer = vec![0; reader.output_buffer_size().unwrap()];
    let info = reader.next_frame(&mut buffer).unwrap();
    let pixels = buffer[..info.buffer_size()]
        .chunks(info.color_type.samples())
        .map(|p| [p[0], p[1], p[2]])
        .collect();
    (info.width, info.height, pixels)
}

fn case_names(cases: &Value) -> Vec<&String> {
    cases["cases"].as_object().unwrap().keys().collect()
}

#[test]
fn pictures_and_html_in_svg_have_the_pixels_of_pinned_chromium() {
    let cases = read_json("cases.json");
    let mut found = Vec::new();
    let mut report = String::new();
    for scale in SCALES {
        for case in case_names(&cases) {
            if cfg!(not(target_os = "linux")) && TEXT.contains(&case.as_str()) {
                continue;
            }
            let page = Page::new(&cases, case, scale.parse().unwrap());
            let png = page.document.render_to_png_buffer().unwrap();
            if let Some(directory) = std::env::var_os("PIXEL_OUT") {
                let file = PathBuf::from(directory).join(format!("{case}@{scale}.png"));
                std::fs::write(file, &png).unwrap();
            }
            let expected = decode(&std::fs::read(fixture(&format!("{case}@{scale}.png"))).unwrap());
            let actual = decode(&png);
            assert_eq!((actual.0, actual.1), (expected.0, expected.1), "{case}");
            let mut largest = 0;
            let mut differing = 0;
            for (a, b) in actual.2.iter().zip(&expected.2) {
                let by = (0..3).map(|i| a[i].abs_diff(b[i])).max().unwrap();
                largest = largest.max(by);
                differing += usize::from(by > 0);
            }
            if differing > 0 {
                found.push((case.clone(), scale, differing));
                report +=
                    &format!("(\"{case}\", \"{scale}\", {differing}), // at most {largest}\n");
            }
        }
    }
    let gaps: Vec<_> = PIXEL_GAPS
        .iter()
        .filter(|(case, ..)| cfg!(target_os = "linux") || !TEXT.contains(case))
        .map(|(case, scale, count)| (case.to_string(), *scale, *count))
        .collect();
    assert!(found == gaps, "differing pixels:\n{report}");
}

#[test]
fn boxes_hits_and_events_in_svg_are_those_of_pinned_chromium() {
    let cases = read_json("cases.json");
    let oracle = read_json("chromium-linux.json");
    assert_eq!(oracle["chromium"], "147.0.7727.50");
    let mut differences = Vec::new();
    for case in case_names(&cases) {
        let expected = &oracle["records"][case];
        let page = Page::new(&cases, case, 1.0);
        for (id, element) in &page.named {
            let expected = &expected["rects"][id];
            let rect = element.bounding_rect().unwrap();
            let rect = rect.map_or([0.0; 4], |r| [r.x, r.y, r.width, r.height]);
            let near =
                (0..4).all(|i| (f64::from(rect[i]) - expected[i].as_f64().unwrap()).abs() < 0.001);
            if !near {
                differences.push(format!(
                    "{case}: box of {id}: {rect:?}, Chromium {expected}"
                ));
            }
        }
        for (row, expected) in expected["hits"].as_array().unwrap().iter().enumerate() {
            let y = (row * 10 + 5) as f32;
            let hits: Vec<_> = (0..expected.as_array().unwrap().len())
                .map(|column| {
                    let x = (column * 10 + 5) as f32;
                    page.id_of(page.document.hit_test(x, y).unwrap())
                })
                .collect();
            if json!(hits) != *expected {
                differences.push(format!(
                    "{case}: hits at y={y}:\n  {}\n  {expected}",
                    json!(hits)
                ));
            }
        }
        let focusable: Vec<_> = page
            .named
            .iter()
            .filter(|(_, element)| {
                let _ = element.focus();
                let active = page.document.focused_element().unwrap();
                active.is_some_and(|active| active.is_same_node(element).unwrap())
            })
            .map(|(id, _)| id)
            .collect();
        if json!(focusable) != expected["focusable"] {
            differences.push(format!(
                "{case}: focusable {}, Chromium {}",
                json!(focusable),
                expected["focusable"]
            ));
        }
        let events = json!(*page.events.borrow());
        if events != expected["events"] {
            differences.push(format!(
                "{case}: events {events}, Chromium {}",
                expected["events"]
            ));
        }
    }
    let gaps = differences
        .iter()
        .map(|difference| OTHER_GAPS.iter().find(|gap| difference.starts_with(**gap)));
    assert!(
        gaps.clone().all(|gap| gap.is_some()) && gaps.count() == OTHER_GAPS.len(),
        "{}",
        differences.join("\n")
    );
}
