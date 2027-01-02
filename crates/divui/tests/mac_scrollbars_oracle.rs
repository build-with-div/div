//! The scroll bars of macOS, compared with Chrome for Testing 147 on a Mac:
//! the room they take, their pixels at rest, under the mouse and pressed, what
//! a press and a drag scroll, and when overlay bars show, fade and get wide.
//!
//! `tools/qualification/capture_mac_scrollbars_oracle.py` made the recording.
//! Div draws these bars itself, so the comparison runs on every system.

use div::prelude::*;
use div::{Modifiers, MouseButton, PointerInput, PointerInputKind, StylePreset, ViewportMetrics};
use serde_json::{json, Value};
use std::collections::BTreeMap;
use std::sync::OnceLock;

const KINDS: [&str; 2] = ["classic", "overlay"];

fn record() -> &'static Value {
    static RECORD: OnceLock<Value> = OnceLock::new();
    RECORD.get_or_init(|| {
        serde_json::from_str(include_str!(
            "../../../tests/fidelity/fixtures/mac-scrollbars-v1/chromium.json"
        ))
        .unwrap()
    })
}

fn number(value: &Value) -> f64 {
    value.as_f64().unwrap()
}

/// A box as the recorder has it.
struct Case {
    width: f64,
    height: f64,
    style: String,
    content: (f64, f64),
    left: f64,
    top: f64,
}

fn cases(name: &str) -> Vec<Case> {
    let boxes = record()[name].as_array().unwrap();
    placed(boxes.iter().map(|one| {
        let style = one[2].as_str().unwrap().to_owned();
        let size = |index: usize| number(&one[index]);
        ((size(0), size(1)), style, (size(3), size(4)))
    }))
}

type Shape = ((f64, f64), String, (f64, f64));

/// The boxes where the recorder puts them: in rows, from the left.
fn placed(shapes: impl Iterator<Item = Shape>) -> Vec<Case> {
    let (mut left, mut top, mut tallest) = (10.0, 10.0, 0.0);
    let mut cases = Vec::new();
    for ((width, height), style, content) in shapes {
        if left + width + 10.0 > number(&record()["width"]) {
            (left, top, tallest) = (10.0, top + tallest + 10.0, 0.0);
        }
        cases.push(Case {
            width,
            height,
            style,
            content,
            left,
            top,
        });
        left += width + 10.0;
        tallest = f64::max(tallest, height);
    }
    cases
}

struct Page {
    document: Document,
    boxes: Vec<Element>,
    time: f64,
}

impl Page {
    fn empty(kind: &str, scale: f64, jumps: bool) -> Self {
        let size = |name: &str| number(&record()[name]);
        let viewport = ViewportMetrics::from_logical_size(size("width"), size("height"), scale);
        let document = Document::with_viewport_metrics(viewport.unwrap()).unwrap();
        document.set_style_preset(StylePreset::BROWSER).unwrap();
        document
            .set_mac_scroll_bars(kind == "overlay", jumps)
            .unwrap();
        Self {
            document,
            boxes: Vec::new(),
            time: 0.0,
        }
    }

    fn with(cases: &[Case], kind: &str, scale: f64, jumps: bool) -> Self {
        let mut page = Self::empty(kind, scale, jumps);
        let body = page.document.body();
        body.set_attribute("style", "margin:0;background:#fff")
            .unwrap();
        for case in cases {
            let (width, height) = case.content;
            page.add(
                "div",
                &format!(
                    "position:absolute;box-sizing:border-box;left:{}px;top:{}px;width:{}px;\
                     height:{}px;overflow:auto;{}",
                    case.left, case.top, case.width, case.height, case.style
                ),
            );
            let inner = Element::create(&page.document, "div").unwrap();
            let size = format!("width:{width}px;height:{height}px");
            inner.set_attribute("style", &size).unwrap();
            page.boxes.last().unwrap().append_child(&inner).unwrap();
        }
        page.document.update_all().unwrap();
        page
    }

    fn add(&mut self, tag: &str, style: &str) {
        let element = Element::create(&self.document, tag).unwrap();
        element.set_attribute("style", style).unwrap();
        self.document.body().append_child(&element).unwrap();
        self.boxes.push(element);
    }

    fn scroll(&self, index: usize, left: f64, top: f64) {
        let rtl = self.boxes[index]
            .get_attribute("style")
            .unwrap()
            .unwrap()
            .contains("rtl");
        let left = if rtl { -left } else { left };
        self.boxes[index].scroll_to(left, top).unwrap();
    }

    fn pass(&mut self, milliseconds: f64) {
        self.time += milliseconds;
        self.document.advance_time(self.time).unwrap();
    }

    fn mouse(&self, kind: PointerInputKind, x: f64, y: f64, modifiers: Modifiers) {
        let input = PointerInput::mouse(kind, x as f32, y as f32)
            .with_button(MouseButton::Main)
            .with_modifiers(modifiers);
        self.document.dispatch_pointer_input(input).unwrap();
    }

    /// The pixels of a part of the page, as the recorder writes them.
    fn picture(&self, (left, top): (f64, f64), (width, height): (f64, f64), scale: f64) -> Picture {
        self.document.update_all().unwrap();
        let bitmap = self.document.render_to_bitmap().unwrap();
        let at = |value: f64| (value * scale) as usize;
        let row = bitmap.width() as usize;
        (at(top)..at(top + height))
            .map(|y| {
                (at(left)..at(left + width))
                    .map(|x| {
                        let pixel = &bitmap.pixels()[(y * row + x) * 4..];
                        [pixel[0], pixel[1], pixel[2]]
                    })
                    .collect()
            })
            .collect()
    }

    fn box_picture(&self, case: &Case, scale: f64) -> Picture {
        self.picture((case.left, case.top), (case.width, case.height), scale)
    }
}

type Picture = Vec<Vec<[u8; 3]>>;

fn recorded_picture(value: &Value) -> Picture {
    let mut rows = Vec::new();
    for row in value.as_array().unwrap() {
        let mut pixels = Vec::new();
        for run in row[1].as_array().unwrap() {
            let hex = u32::from_str_radix(run[1].as_str().unwrap(), 16).unwrap();
            let pixel = [(hex >> 16) as u8, (hex >> 8) as u8, hex as u8];
            pixels.extend(std::iter::repeat_n(pixel, number(&run[0]) as usize));
        }
        rows.extend(std::iter::repeat_n(pixels, number(&row[0]) as usize));
    }
    rows
}

/// What differs, or nothing. Two levels of a channel may: Chrome's tracks are
/// not quite even. So may `edge` levels on the round ends of a thumb, where
/// one pixel differs between two places of the same thumb in Chrome as well.
fn difference(found: &Picture, expected: &Picture, edge: u8) -> Option<String> {
    let mut wrong = 0;
    let mut first = None;
    let mut largest = 0;
    for (y, (found, expected)) in found.iter().zip(expected).enumerate() {
        for (x, (found, wanted)) in found.iter().zip(expected).enumerate() {
            let most = (0..3).map(|i| found[i].abs_diff(wanted[i])).max().unwrap();
            let flat = [x.wrapping_sub(1), x + 1]
                .iter()
                .all(|beside| expected.get(*beside).is_none_or(|one| one == wanted));
            if most > if flat { 2 } else { edge } {
                wrong += 1;
                largest = largest.max(most);
                first.get_or_insert_with(|| format!("({x}, {y}): {found:?}, not {wanted:?}"));
            }
        }
    }
    first.map(|first| format!("{wrong} pixels, by {largest} at most, first {first}"))
}

/// Compare everything and report all differences at once.
#[derive(Default)]
struct Report(Vec<String>);

impl Report {
    fn picture(&mut self, name: String, found: &Picture, expected: &Value) {
        self.compare(name, found, &recorded_picture(expected));
    }

    fn compare(&mut self, name: String, found: &Picture, expected: &Picture) {
        if let Some(what) = difference(found, expected, 20) {
            self.0.push(format!("{name}: {what}"));
        }
    }

    fn equal(&mut self, name: String, found: Value, expected: &Value) {
        if found != *expected {
            self.0.push(format!("{name}: {found}, not {expected}"));
        }
    }

    fn done(self) {
        assert!(
            self.0.is_empty(),
            "{} differ:\n{}",
            self.0.len(),
            self.0.join("\n")
        );
    }
}

fn each(mut compare: impl FnMut(&mut Report, &str, f64, &Value)) {
    let mut report = Report::default();
    for kind in KINDS {
        for (name, scale) in [("1", 1.0), ("2", 2.0)] {
            compare(&mut report, kind, scale, &record()[kind][name]);
        }
    }
    report.done();
}

fn still(name: &str) {
    each(|report, kind, scale, record| {
        let cases = cases(name);
        let page = Page::with(&cases, kind, scale, false);
        let room: Vec<Value> = page
            .boxes
            .iter()
            .map(|element| {
                json!([
                    element.offset_width().unwrap() - element.client_width().unwrap(),
                    element.offset_height().unwrap() - element.client_height().unwrap()
                ])
            })
            .collect();
        report.equal(
            format!("{kind} at {scale}, room"),
            json!(room),
            &record[name]["room"],
        );
        for (offset, pictures) in record[name]["pictures"].as_object().unwrap() {
            let offset: f64 = offset.parse().unwrap();
            for (index, case) in cases.iter().enumerate() {
                page.scroll(index, 0.0, 0.0);
                page.scroll(index, offset, offset);
                report.picture(
                    format!("{kind} at {scale}, {name} {index} at {offset}"),
                    &page.box_picture(case, scale),
                    &pictures[index],
                );
            }
        }
    });
}

#[test]
fn thumbs_have_the_lengths_and_places_of_the_recording() {
    still("lengths");
}

#[test]
fn bars_look_like_the_recording_in_every_style() {
    still("looks");
}

/// The mouse on a bar of each box, the vertical one if there is one.
fn used(boxes: &str, job: &str) {
    each(|report, kind, scale, record| {
        let cases = cases(boxes);
        let mut page = Page::with(&cases, kind, scale, false);
        for (index, case) in cases.iter().enumerate() {
            let recorded = &record[job][index.to_string()];
            let border = if case.style.contains("border") {
                3.0
            } else {
                0.0
            };
            let (x, y) = if case.content.1 == 1.0 && case.content.0 > 1.0 {
                (15.0, case.height - 5.0)
            } else if case.style.contains("rtl") {
                (5.0, 31.0)
            } else {
                (case.width - 5.0 - border, (case.height / 2.0).min(31.0))
            };
            let (x, y) = (case.left + x, case.top + y);
            page.scroll(index, 21.0, 21.0);
            page.mouse(PointerInputKind::Move, x, y, Modifiers::NONE);
            for _ in 0..8 {
                page.pass(150.0);
            }
            let name = format!("{kind} at {scale}, {boxes} {index}");
            let found = page.box_picture(case, scale);
            report.picture(format!("{name} hovered"), &found, &recorded["hovered"]);
            page.mouse(PointerInputKind::Down, x, y, Modifiers::NONE);
            let found = page.box_picture(case, scale);
            report.picture(format!("{name} pressed"), &found, &recorded["pressed"]);
            page.mouse(PointerInputKind::Up, x, y, Modifiers::NONE);
            page.mouse(PointerInputKind::Move, 1.0, 1.0, Modifiers::NONE);
        }
    });
}

#[test]
fn the_mouse_on_a_thumb_changes_the_bar() {
    used("looks", "used");
}

#[test]
fn tracks_of_every_length_look_like_the_recording() {
    used("tracks", "tracks");
}

#[test]
fn presses_and_drags_scroll_as_far_as_recorded() {
    each(|report, kind, scale, record| {
        let recorded = record["scrolls"].as_object().unwrap();
        let recorded: BTreeMap<u32, &Value> = recorded
            .iter()
            .map(|(content, rows)| (content.parse().unwrap(), rows))
            .collect();
        let cases = placed(
            recorded
                .keys()
                .map(|content| ((60.0, 100.0), String::new(), (1.0, f64::from(*content)))),
        );
        for (index, (content, rows)) in recorded.into_iter().enumerate() {
            for (name, row) in rows.as_object().unwrap() {
                let mut page = Page::with(&cases, kind, scale, false);
                let case = &cases[index];
                page.scroll(index, 0.0, 5.0);
                let moves = row["moves"].as_array().unwrap();
                let at = |one: &Value| (case.left + number(&one[0]), case.top + number(&one[1]));
                let (x, y) = at(&moves[0]);
                let mut offsets = Vec::new();
                page.mouse(PointerInputKind::Down, x, y, Modifiers::NONE);
                for one in &moves[1..] {
                    let (x, y) = at(one);
                    page.mouse(PointerInputKind::Move, x, y, Modifiers::NONE);
                    offsets.push(page.boxes[index].scroll_top().unwrap());
                }
                let (x, y) = at(moves.last().unwrap());
                page.mouse(PointerInputKind::Up, x, y, Modifiers::NONE);
                if moves.len() == 1 {
                    for _ in 0..40 {
                        page.pass(16.0);
                    }
                    offsets.push(page.boxes[index].scroll_top().unwrap());
                }
                let expected: Vec<f64> = row["offsets"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .map(number)
                    .collect();
                report.equal(
                    format!("{kind} at {scale}, {name} in {content}"),
                    json!(offsets
                        .iter()
                        .map(|one| f64::from(*one))
                        .collect::<Vec<_>>()),
                    &json!(expected),
                );
            }
        }
    });
}

#[test]
fn text_areas_and_pages_have_the_recorded_bars() {
    each(|report, kind, scale, record| {
        let mut page = Page::empty(kind, scale, false);
        let body = page.document.body();
        body.set_attribute("style", "margin:0;background:#fff")
            .unwrap();
        // Where a thumb is depends on the height of the lines, which is that of
        // the system's font: the recording has the lines of a Mac.
        let (line, content) = if scale == 1.0 {
            (15.0, 454)
        } else {
            (15.5, 469)
        };
        let lines = if cfg!(target_os = "macos") {
            String::new()
        } else {
            format!("line-height:{line}px;")
        };
        for (index, style) in recorded_styles("areas").enumerate() {
            let left = 10 + 130 * index;
            page.add(
                "textarea",
                &format!(
                    "position:absolute;left:{left}px;top:10px;width:120px;height:80px;\
                     box-sizing:border-box;margin:0;{lines}{style}"
                ),
            );
            page.boxes[index]
                .set_control_value(&"\n".repeat(29))
                .unwrap();
        }
        page.document.update_all().unwrap();
        for index in 0..page.boxes.len() {
            let height = page.boxes[index].scroll_height().unwrap();
            assert_eq!(height, content, "{kind} at {scale}, text area {index}");
            page.scroll(index, 0.0, 21.0);
            let found = page.picture((10.0 + 130.0 * index as f64, 10.0), (120.0, 80.0), scale);
            let recorded = recorded_picture(&record["areas"]["pictures"][index]);
            // The round corners of the border are not a scroll bar's.
            let inside = |picture: Picture| {
                let skip = 2 * scale as usize;
                let rows = picture[skip..picture.len() - skip].iter();
                rows.map(|row| row[skip..row.len() - skip].to_vec())
                    .collect::<Picture>()
            };
            report.compare(
                format!("{kind} at {scale}, text area {index}"),
                &inside(found),
                &inside(recorded),
            );
        }
        let pages = crate::record()["pages"].as_array().unwrap();
        for (index, styles) in pages.iter().enumerate() {
            let page = Page::empty(kind, scale, false);
            let style = |which: usize| styles[which].as_str().unwrap();
            let (html, body) = (page.document.document_element(), page.document.body());
            html.set_attribute("style", style(0)).unwrap();
            body.set_attribute("style", &format!("margin:0;height:2000px;{}", style(1)))
                .unwrap();
            page.document.update_all().unwrap();
            html.scroll_to(30.0, 40.0).unwrap();
            let (width, height) = (
                number(&crate::record()["width"]),
                number(&crate::record()["height"]),
            );
            let recorded = &record["pages"]["pictures"][index];
            let name = format!("{kind} at {scale}, page {index}");
            let found = page.picture((width - 60.0, height - 100.0), (60.0, 100.0), scale);
            report.picture(format!("{name}, end"), &found, &recorded["end"]);
            let found = page.picture((width - 60.0, 0.0), (60.0, 60.0), scale);
            report.picture(format!("{name}, start"), &found, &recorded["start"]);
        }
    });
}

fn recorded_styles(name: &str) -> impl Iterator<Item = &'static str> {
    let styles = record()[name].as_array().unwrap();
    styles.iter().map(|style| style.as_str().unwrap())
}
