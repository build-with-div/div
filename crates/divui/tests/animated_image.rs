//! Animated GIFs against pinned Chromium 147: the pixels of every frame, how
//! long each is shown, how often a file plays, and what an element shows
//! after a change to the page.
//!
//! `tests/fidelity/fixtures/animated-image-v1` comes from
//! `tools/qualification/capture_animated_image_oracle.py`.

#[path = "support/recorded_fonts.rs"]
mod recorded_fonts;

use div::{Document, Element, Image, Namespace};
use serde_json::Value;
use std::collections::BTreeMap;

const RECORD: &str =
    include_str!("../../../tests/fidelity/fixtures/animated-image-v1/chromium-linux.json");

macro_rules! files {
    ($($name:literal),* $(,)?) => {
        [$(($name, include_bytes!(concat!(
            "../../../tests/fidelity/fixtures/animated-image-v1/", $name, ".gif"
        )).as_slice())),*]
    };
}

const FILES: &[(&str, &[u8])] = &files![
    "whole",
    "kept",
    "cleared",
    "restored",
    "transparent",
    "small-first",
    "cleared-first",
    "restored-first",
    "palettes",
    "interlaced",
    "past-the-edge",
    "wide-first",
    "play-once",
    "play-3",
    "one-frame",
    "cut-short",
    "clock",
    "once",
];

/// The colours of the frames of `clock.gif` and `once.gif`.
const CLOCK: [[u8; 3]; 10] = [
    [255, 0, 0],
    [0, 128, 0],
    [0, 0, 255],
    [255, 255, 0],
    [255, 0, 255],
    [0, 255, 255],
    [255, 255, 255],
    [0, 0, 0],
    [128, 128, 128],
    [255, 128, 0],
];

/// What Div shows where it differs. Two URLs for the same bytes are one image
/// here, with one time. And an image is gone with the last element that shows
/// it: Chromium keeps both until its garbage collection, so there an image
/// that comes back can go on.
const GAPS: &[(&str, &str)] = &[
    ("another URL has its own time", "[[5,5]]"),
    ("removed and added", "[[null,0]]"),
    ("added again after the end", "[[null,1],[null,3]]"),
];

fn record() -> Value {
    serde_json::from_str(RECORD).unwrap()
}

fn file(name: &str) -> &'static [u8] {
    FILES.iter().find(|(other, _)| *other == name).unwrap().1
}

fn page(width: i32, height: i32) -> Document {
    let document = Document::new(width, height).unwrap();
    document
        .body()
        .set_attribute("style", "margin: 0; background: #c0c0c0")
        .unwrap();
    document
}

fn picture(document: &Document, bytes: &[u8]) -> Element {
    let image = Element::create(document, "img").unwrap();
    image.set_attribute("style", "display: block").unwrap();
    image
        .set_image(&Image::from_bytes(bytes.to_vec()).unwrap())
        .unwrap();
    document.body().append_child(&image).unwrap();
    image
}

/// The painted pixel at `x`, `y`.
fn pixel(document: &Document, x: usize, y: usize) -> [u8; 3] {
    let bitmap = document.render_to_bitmap().unwrap();
    let at = y * bitmap.stride() + x * 4;
    let bytes = &bitmap.pixels()[at..at + 3];
    [bytes[0], bytes[1], bytes[2]]
}

#[test]
fn every_frame_has_chromiums_pixels() {
    let record = record();
    let mut different = Vec::new();
    for (name, expected) in record["frames"].as_object().unwrap() {
        let document = page(16, 16);
        let image = picture(&document, file(name));
        let natural = [
            image.natural_width().unwrap(),
            image.natural_height().unwrap(),
        ];
        assert_eq!(serde_json::json!(natural), expected["natural"], "{name}");
        let mut time = 0.0;
        for (index, frame) in expected["frames"].as_array().unwrap().iter().enumerate() {
            document.begin_frame(time).unwrap();
            let bitmap = document.render_to_bitmap().unwrap();
            let colors = frame["colors"].as_array().unwrap();
            for (y, row) in frame["rows"].as_array().unwrap().iter().enumerate() {
                for (x, color) in row.as_str().unwrap().chars().enumerate() {
                    let color = colors[color.to_digit(36).unwrap() as usize]
                        .as_str()
                        .unwrap();
                    // Every pixel is opaque or transparent.
                    let expected = if color.ends_with("00") {
                        "c0c0c0"
                    } else {
                        &color[..6]
                    };
                    let at = y * bitmap.stride() + x * 4;
                    let [r, g, b] = bitmap.pixels()[at..at + 3] else {
                        unreachable!()
                    };
                    let painted = format!("{r:02x}{g:02x}{b:02x}");
                    if painted != expected {
                        different.push(format!(
                            "{name} {index} ({x}, {y}): {painted}, not {expected}"
                        ));
                    }
                }
            }
            time += frame["duration_ms"].as_f64().unwrap();
        }
    }
    assert!(different.is_empty(), "{}", different.join("\n"));
}

#[test]
fn a_gif_in_svg_plays_in_step_with_an_img() {
    let record = record();
    let (name, _) = record["frames"].as_object().unwrap().iter().next().unwrap();
    let document = page(32, 16);
    let beside = picture(&document, file(name));
    let width = beside.natural_width().unwrap() as usize;
    let shown = Image::from_bytes(file(name).to_vec()).unwrap();
    let root = Element::create_ns(&document, Namespace::Svg, "svg").unwrap();
    root.set_attribute(
        "style",
        "position: absolute; left: 16px; top: 0; width: 16px; height: 16px",
    )
    .unwrap();
    let image = Element::create_ns(&document, Namespace::Svg, "image").unwrap();
    image.set_attribute("href", shown.url()).unwrap();
    root.append_child(&image).unwrap();
    document.body().append_child(&root).unwrap();
    let mut seen = Vec::new();
    let mut time = 0.0;
    for frame in record["frames"][name]["frames"].as_array().unwrap() {
        document.begin_frame(time).unwrap();
        let bitmap = document.render_to_bitmap().unwrap();
        let mut now = Vec::new();
        for row in bitmap.pixels().chunks_exact(bitmap.stride()) {
            assert_eq!(
                row[..width * 4],
                row[16 * 4..][..width * 4],
                "{name} at {time}"
            );
            now.extend_from_slice(&row[..width * 4]);
        }
        seen.push(now);
        time += frame["duration_ms"].as_f64().unwrap();
    }
    assert!(seen.len() > 1 && seen[0] != seen[1]);
}

/// `file` with these delays in hundredths of a second.
fn with_delays(file: &[u8], delays: &[u16]) -> Vec<u8> {
    let mut file = file.to_vec();
    let controls: Vec<_> = file
        .windows(3)
        .enumerate()
        .filter(|(_, bytes)| *bytes == [0x21, 0xf9, 4])
        .map(|(at, _)| at)
        .collect();
    assert_eq!(controls.len(), delays.len());
    for (at, delay) in controls.into_iter().zip(delays) {
        file[at + 4..at + 6].copy_from_slice(&delay.to_le_bytes());
    }
    file
}

/// The times at which the picture shows another frame, and the last one,
/// until `end`.
fn changes(document: &Document, end: f64) -> (Vec<f64>, [u8; 3]) {
    document.begin_frame(0.0).unwrap();
    let mut times = Vec::new();
    while let Some(next) = document.next_image_frame().unwrap().filter(|at| *at < end) {
        let before = pixel(document, 4, 4);
        document.begin_frame(next - 0.5).unwrap();
        assert_eq!(pixel(document, 4, 4), before, "before {next}");
        document.begin_frame(next).unwrap();
        assert_ne!(pixel(document, 4, 4), before, "at {next}");
        times.push(next);
    }
    (times, pixel(document, 4, 4))
}

#[test]
fn a_delay_lasts_as_long_as_in_chromium() {
    for (delay, shown) in record()["delays"].as_object().unwrap() {
        let shown = shown.as_f64().unwrap();
        let bytes = with_delays(file("play-3"), &[40, delay.parse().unwrap()]);
        let document = page(16, 16);
        picture(&document, &bytes);
        let (times, _) = changes(&document, 1000.0);
        assert_eq!(times[..2], [400.0, 400.0 + shown], "{delay}");
    }
}

#[test]
fn a_file_plays_as_often_as_in_chromium() {
    for (count, expected) in record()["plays"].as_object().unwrap() {
        let bytes = if count == "none" {
            file("play-once").to_vec()
        } else {
            let mut bytes = file("play-3").to_vec();
            let at = bytes
                .windows(11)
                .position(|bytes| bytes == b"NETSCAPE2.0")
                .unwrap();
            bytes[at + 13] = count.parse().unwrap();
            bytes
        };
        let document = page(16, 16);
        picture(&document, &bytes);
        let (times, last) = changes(&document, f64::INFINITY);
        // Two frames: every play after the first is two changes more.
        assert_eq!(
            Value::from((times.len() + 1) / 2),
            expected["plays"],
            "{count}"
        );
        assert_eq!(
            last,
            CLOCK[expected["ends_on"].as_u64().unwrap() as usize],
            "{count}"
        );
    }
}

/// The page of a timeline and its elements by name.
struct Timeline {
    document: Document,
    elements: BTreeMap<String, Element>,
}

impl Timeline {
    fn new() -> Self {
        let document = page(60, 60);
        document
            .set_resource_provider(|name| {
                let name = name.trim_start_matches('/').split('?').next()?;
                let name = name.strip_suffix(".gif")?;
                Some(file(name).to_vec())
            })
            .unwrap();
        document
            .body()
            .set_attribute(
                "style",
                "margin: 0; background: #c0c0c0; height: 60px; overflow: hidden",
            )
            .unwrap();
        Self {
            document,
            elements: BTreeMap::new(),
        }
    }

    fn place(&mut self, name: &str, id: &str, more: &str) -> Element {
        let element = Element::create(&self.document, name).unwrap();
        let left = if id == "a" { 0 } else { 20 };
        let style = format!(
            "position: absolute; top: 0; left: {left}px; width: 20px; height: 20px; {more}"
        );
        element.set_attribute("style", &style).unwrap();
        self.document.body().append_child(&element).unwrap();
        self.elements.insert(id.into(), element.clone());
        element
    }

    /// One step of the capture's script.
    fn step(&mut self, step: &str) {
        let (call, rest) = step.split_once(')').unwrap();
        let (function, arguments) = call.split_once('(').unwrap();
        let arguments: Vec<_> = arguments
            .split(',')
            .map(|argument| argument.trim().trim_matches('\''))
            .collect();
        let id = arguments[0];
        let element = match function {
            "add" => {
                let image = self.place("img", id, "");
                image.set_attribute("src", arguments[1]).unwrap();
                image
            }
            "box" => self.place("div", id, "background-size: 100% 100%;"),
            "get" => self.elements[id].clone(),
            _ => panic!("{step}"),
        };
        if rest == ".remove()" {
            self.elements.remove(id);
            element.remove().unwrap();
        } else if let Some((target, value)) = rest.split_once(" = ") {
            let value = value.trim_matches('\'');
            match target {
                ".src" => element.set_attribute("src", value).unwrap(),
                ".style.backgroundImage" => element.set_style("background-image", value).unwrap(),
                target => {
                    let name = target.strip_prefix(".style.").unwrap();
                    let value = match (name, value) {
                        ("display", "") => "inline",
                        ("visibility", "") => "visible",
                        ("top", "0") => "0px",
                        _ => value,
                    };
                    element.set_style(name, value).unwrap();
                }
            }
        } else {
            assert_eq!(rest, "", "{step}");
        }
    }

    fn shown(&self) -> Vec<Option<usize>> {
        [10, 30]
            .map(|x| {
                let color = pixel(&self.document, x, 10);
                CLOCK.iter().position(|clock| *clock == color)
            })
            .to_vec()
    }
}

#[test]
fn time_goes_on_as_in_chromium() {
    let mut different = Vec::new();
    for (name, timeline) in record()["timelines"].as_object().unwrap() {
        let mut page = Timeline::new();
        page.document.begin_frame(0.0).unwrap();
        let mut reads = Vec::new();
        let mut time = 0.0;
        for step in timeline["steps"].as_array().unwrap() {
            let at = 100.0 + step[0].as_f64().unwrap();
            // A window draws all the time.
            while time < at {
                time = f64::min(time + 50.0, at);
                page.document.begin_frame(time).unwrap();
                page.shown();
            }
            match step[1].as_str().unwrap() {
                "read" => reads.push(page.shown()),
                step => {
                    page.step(step);
                    page.document.begin_frame(time).unwrap();
                    page.shown();
                }
            }
        }
        let expected = GAPS
            .iter()
            .find(|(gap, _)| gap == name)
            .map_or_else(|| timeline["reads"].to_string(), |(_, div)| (*div).into());
        let reads = serde_json::json!(reads);
        if GAPS.iter().any(|(gap, _)| gap == name) {
            assert_ne!(reads, timeline["reads"], "{name} is a closed gap");
        }
        if reads.to_string() != expected {
            different.push(format!("{name}: {reads}, not {expected}"));
        }
    }
    assert!(different.is_empty(), "{}", different.join("\n"));
}

#[test]
fn a_still_image_asks_for_no_frame() {
    let document = page(16, 16);
    picture(&document, file("one-frame"));
    document.begin_frame(0.0).unwrap();
    assert_eq!(document.next_image_frame().unwrap(), None);
    let clock = picture(&document, file("clock"));
    document.begin_frame(10.0).unwrap();
    assert_eq!(document.next_image_frame().unwrap(), Some(410.0));
    // One that is not painted moves nothing.
    clock.set_style("display", "none").unwrap();
    document.begin_frame(20.0).unwrap();
    assert_eq!(document.next_image_frame().unwrap(), None);
}
