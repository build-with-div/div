//! `<video>` with frames from the application against pinned Chromium 147:
//! the events, the order of the callbacks, what a canvas draws of it, the
//! size of its box, and its pixels at four device scales.
//!
//! `tests/fidelity/fixtures/video-frames-v1` comes from
//! `tools/qualification/capture_video_frames_oracle.py`, whose page feeds raw
//! RGBA frames to the element. A picture that differs is in `GAPS`, and a box
//! in `BOX_GAPS`; the tests fail when a list is out of date in either
//! direction.
#![cfg(feature = "testing")]

#[path = "support/arm_video.rs"]
mod arm_video;

use div::prelude::*;
use div::video::{HtmlVideoElement, VideoFrame, VideoReadyState, VideoSource};
use div::{
    Bitmap, CanvasRenderingContext2dSettings, HtmlCanvasElement, MouseButton, PointerInput,
    PointerInputKind,
};
use serde_json::{json, Value};
use std::cell::RefCell;
use std::collections::BTreeMap;
use std::path::PathBuf;
use std::rc::Rc;

/// What Chrome fires for a stream of frames and Div does too. The others
/// (`durationchange`, `canplay`, `play` and so on) are about a player.
const EVENTS: [&str; 7] = [
    "abort",
    "emptied",
    "loadstart",
    "resize",
    "loadedmetadata",
    "loadeddata",
    "error",
];

/// The device scales of the screenshots.
const SCALES: [&str; 4] = ["1", "1.25", "1.5", "2"];

/// Scene, cell, and at each scale the number of pixels that differ and the
/// largest difference of a channel; and why.
type Gap = (&'static str, usize, [(usize, u8); 4], &'static str);

/// A sample whose place is exactly between two of the filter's sixteen steps
/// takes the other one: some rows or columns are one step off.
const SIXTEENTH: &str = "a filter step";
/// The soft pixels on the edge of a rounded or circular clip. With a clip
/// margin that is no whole number of device pixels, the curve is up to a pixel
/// off.
const CORNER: &str = "a rounded edge";
/// A picture between two pixels whose element has paint containment goes to
/// the other one.
const CONTAINED: &str = "paint containment";
/// Chrome puts the half transparent layer together with another rounding, and
/// without a background it fades the last half texel at the right and bottom.
const OPACITY: &str = "opacity";
/// The filter and the soft edges of a picture that is turned.
const TURNED: &str = "a rotation";
/// The filter of a picture under a scaling transform. Its edges are right.
const SCALED: &str = "a scaling transform";
/// A poster is Chrome's `<img>` to the pixel. Div's image has soft edges
/// between two device pixels where Chrome's has hard ones, and some colors
/// are one level off.
const IMAGE: &str = "the painting of images";

const GAPS: &[Gap] = &[
    ("box", 0, [(3, 16), (8, 20), (9, 32), (14, 32)], CORNER),
    ("box", 1, [(0, 0), (0, 0), (0, 0), (103, 16)], SIXTEENTH),
    (
        "box",
        2,
        [(298, 8), (438, 16), (498, 16), (865, 36)],
        CORNER,
    ),
    ("box", 3, [(7, 3), (23, 1), (25, 8), (7, 16)], CORNER),
    ("box", 6, [(0, 0), (0, 0), (0, 0), (648, 16)], SIXTEENTH),
    (
        "box",
        7,
        [(6291, 2), (9815, 9), (14159, 2), (25164, 9)],
        OPACITY,
    ),
    ("box", 10, [(0, 0), (0, 0), (210, 16), (380, 16)], SIXTEENTH),
    ("box", 11, [(0, 0), (0, 0), (474, 16), (390, 16)], SIXTEENTH),
    ("fit", 3, [(0, 0), (0, 0), (315, 16), (980, 16)], SIXTEENTH),
    ("fit", 6, [(0, 0), (0, 0), (0, 0), (1083, 16)], SIXTEENTH),
    ("fit", 9, [(0, 0), (0, 0), (248, 16), (0, 0)], SIXTEENTH),
    ("fit", 10, [(0, 0), (0, 0), (0, 0), (309, 16)], SIXTEENTH),
    (
        "more",
        1,
        [(1, 33), (347, 159), (423, 221), (739, 26)],
        CORNER,
    ),
    (
        "more",
        2,
        [(6386, 78), (10043, 64), (14294, 70), (25181, 61)],
        TURNED,
    ),
    (
        "more",
        3,
        [(2139, 58), (2296, 60), (1780, 64), (2324, 65)],
        SCALED,
    ),
    ("more", 6, [(0, 0), (0, 0), (0, 0), (140, 16)], SIXTEENTH),
    (
        "more",
        7,
        [(6288, 50), (9924, 58), (14151, 58), (25152, 58)],
        OPACITY,
    ),
    (
        "more",
        8,
        [(3232, 89), (4987, 89), (7038, 89), (12735, 89)],
        OPACITY,
    ),
    ("more", 9, [(17, 1), (17, 1), (13, 1), (68, 16)], CORNER),
    (
        "more",
        10,
        [(35, 28), (42, 35), (79, 24), (279, 34)],
        CORNER,
    ),
    ("more", 11, [(0, 0), (0, 0), (0, 0), (180, 16)], SIXTEENTH),
    (
        "poster",
        1,
        [(840, 1), (174, 65), (525, 129), (700, 1)],
        IMAGE,
    ),
    ("poster", 2, [(0, 0), (100, 1), (0, 0), (0, 0)], IMAGE),
    (
        "poster",
        3,
        [(716, 1), (511, 114), (384, 122), (586, 2)],
        IMAGE,
    ),
    (
        "clip",
        2,
        [(0, 0), (0, 0), (800, 16), (1498, 16)],
        SIXTEENTH,
    ),
    ("clip", 5, [(0, 0), (0, 0), (0, 0), (78, 16)], SIXTEENTH),
    ("clip", 6, [(0, 0), (0, 0), (42, 16), (224, 16)], SIXTEENTH),
    ("clip", 7, [(0, 0), (0, 0), (0, 0), (160, 16)], SIXTEENTH),
    (
        "clip",
        8,
        [(41, 36), (69, 133), (127, 201), (46, 24)],
        CORNER,
    ),
    (
        "clip",
        10,
        [(0, 0), (0, 0), (556, 16), (188, 16)],
        SIXTEENTH,
    ),
    ("clip", 11, [(0, 0), (0, 0), (834, 16), (0, 0)], SIXTEENTH),
    ("edges", 1, [(0, 0), (0, 0), (0, 0), (160, 16)], SIXTEENTH),
    ("edges", 2, [(0, 0), (0, 0), (60, 16), (80, 16)], SIXTEENTH),
    ("edges", 3, [(0, 0), (0, 0), (0, 0), (160, 16)], SIXTEENTH),
    (
        "edges",
        6,
        [(0, 0), (0, 0), (750, 16), (1400, 16)],
        SIXTEENTH,
    ),
    ("edges", 7, [(0, 0), (0, 0), (201, 16), (0, 0)], SIXTEENTH),
    ("edges", 9, [(0, 0), (0, 0), (17, 23), (85, 16)], CORNER),
    (
        "edges",
        10,
        [(41, 36), (109, 196), (176, 201), (121, 24)],
        CORNER,
    ),
    (
        "edges",
        11,
        [(0, 0), (0, 0), (60, 16), (160, 16)],
        SIXTEENTH,
    ),
    (
        "margins",
        2,
        [(0, 0), (0, 0), (600, 16), (1120, 16)],
        SIXTEENTH,
    ),
    (
        "margins",
        4,
        [(25, 1), (21, 1), (75, 26), (115, 37)],
        CORNER,
    ),
    (
        "margins",
        5,
        [(35, 27), (38, 16), (85, 41), (217, 37)],
        CORNER,
    ),
    (
        "margins",
        6,
        [(0, 0), (0, 0), (3600, 48), (80, 16)],
        CONTAINED,
    ),
    ("margins", 7, [(0, 0), (0, 0), (0, 0), (160, 16)], SIXTEENTH),
    ("margins", 8, [(0, 0), (50, 129), (0, 0), (0, 0)], IMAGE),
    ("margins", 9, [(80, 2), (0, 0), (120, 3), (240, 3)], IMAGE),
    (
        "margins",
        10,
        [(0, 0), (241, 115), (126, 196), (0, 0)],
        IMAGE,
    ),
    (
        "margins",
        11,
        [(0, 0), (700, 62), (660, 129), (0, 0)],
        IMAGE,
    ),
];

/// The state, the index of the case and what Div has instead of Chrome's
/// size: a flex item with a natural ratio that is stretched to the height of
/// its line shrinks here, and does not in Chrome. An `<img>` differs the same
/// way, so this is a gap of the flex layout.
const BOX_GAPS: &[(&str, usize, [f64; 2])] = &[
    ("poster", 17, [200.0, 120.0]),
    ("poster", 18, [200.0, 120.0]),
    ("frame", 17, [200.0, 120.0]),
    ("frame", 18, [200.0, 120.0]),
];

fn fixture() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../tests/fidelity/fixtures/video-frames-v1")
}

fn oracle() -> Value {
    let text = std::fs::read_to_string(fixture().join("chromium-linux.json")).unwrap();
    serde_json::from_str(&text).unwrap()
}

/// The frame `fill` of the capture script makes.
fn frame(oracle: &Value, name: &str) -> VideoFrame {
    let size = &oracle["frames"][name];
    let [width, height] = [0, 1].map(|index| size[index].as_u64().unwrap() as u32);
    let ramp = |at: u32, length: u32| (at * 255 / (length - 1)) as u8;
    let mut pixels = Vec::new();
    for y in 0..height {
        for x in 0..width {
            let alpha = if name == "clear" { ramp(x, width) } else { 255 };
            let checker = ((x + y) % 2 * 255) as u8;
            pixels.extend([ramp(x, width), ramp(y, height), checker, alpha]);
        }
    }
    VideoFrame::rgba(width, height, &pixels).unwrap()
}

fn app(oracle: &Value, scale: f64) -> HeadlessApp {
    let [width, height] = [0, 1].map(|index| oracle["viewport"][index].as_f64().unwrap());
    let viewport = ViewportMetrics::from_logical_size(width, height, scale).unwrap();
    HeadlessApp::new(viewport).unwrap()
}

/// Run frames until nothing waits.
fn settle(app: &HeadlessApp) {
    for _ in 0..4 {
        app.advance_frame(16.0).unwrap();
    }
    assert!(!app.document().has_pending_events().unwrap());
    assert!(!app.document().has_new_video_frame());
}

fn video(app: &HeadlessApp, parent: &Element) -> HtmlVideoElement {
    let video = HtmlVideoElement::create(app.document()).unwrap();
    parent.append_child(video.element()).unwrap();
    video
}

#[test]
fn events_and_state_follow_chromium() {
    let oracle = oracle();
    let app = app(&oracle, 1.0);
    let video = video(&app, &app.document().body());
    let log = Rc::new(RefCell::new(Vec::new()));
    for name in EVENTS {
        let log = log.clone();
        let flags = oracle["events"]["flags"][name].clone();
        let listener = video.element().on(name, move |event| {
            let ours = json!({"bubbles": event.bubbles(), "cancelable": event.cancelable()});
            assert_eq!(ours, flags, "{name}");
            log.borrow_mut().push(name);
        });
        listener.unwrap();
    }
    let (first, second) = (VideoSource::new(), VideoSource::new());
    for step in oracle["events"]["steps"].as_array().unwrap() {
        let name = step["name"].as_str().unwrap();
        match name {
            "source" => video.set_src_object(Some(&first)).unwrap(),
            "frame" | "same size" => first.push(frame(&oracle, "wide")),
            "other size" => first.push(frame(&oracle, "tall")),
            "replaced" => video.set_src_object(Some(&second)).unwrap(),
            "frame of the other" => second.push(frame(&oracle, "wide")),
            "none" => video.set_src_object(None).unwrap(),
            "no source of frames" | "src again" => {
                video.element().set_attribute("src", "/nothing").unwrap();
            }
            "src removed" => {
                video.element().remove_attribute("src").unwrap();
            }
            "load" => video.load().unwrap(),
            other => panic!("unknown step {other}"),
        }
        settle(&app);
        let mut fired: Vec<&str> = Vec::new();
        for event in step["events"].as_array().unwrap() {
            let event = event.as_str().unwrap();
            // Chrome's player for streams reports its first size twice. The
            // size changes once, and so Div's event comes once.
            if EVENTS.contains(&event) && !fired.contains(&event) {
                fired.push(event);
            }
        }
        let rect = video.element().bounding_rect().unwrap().unwrap();
        assert_eq!(
            json!({
                "events": log.borrow_mut().split_off(0),
                "size": [video.video_width(), video.video_height()],
                "has_frame": video.ready_state() >= VideoReadyState::HaveCurrentData,
                "ended": video.ended(),
                "error": video.error().map_or(0, |error| error.code as u32),
                "box": [rect.width as u32, rect.height as u32],
            }),
            json!({
                "events": fired,
                "size": step["size"],
                "has_frame": step["has_frame"],
                "ended": step["ended"],
                "error": step["error"],
                "box": step["box"],
            }),
            "{name}"
        );
    }
}

#[test]
fn the_end_of_a_source_is_the_end_of_a_file() {
    let oracle = oracle();
    let app = app(&oracle, 1.0);
    let video = video(&app, &app.document().body());
    let events = Rc::new(RefCell::new(Vec::new()));
    let (log, film) = (events.clone(), video.clone());
    let listener = video.element().on("ended", move |event| {
        log.borrow_mut().push(json!({
            "bubbles": event.bubbles(),
            "cancelable": event.cancelable(),
            "ended": film.ended(),
        }));
    });
    listener.unwrap();
    let source = VideoSource::new();
    video.set_src_object(Some(&source)).unwrap();
    source.push(frame(&oracle, "wide"));
    settle(&app);
    assert!(events.borrow().is_empty());
    source.end();
    settle(&app);
    assert_eq!(json!(*events.borrow()), oracle["file"]);
}

#[test]
fn the_callback_for_a_frame_comes_before_the_animation_frame() {
    let oracle = oracle();
    let app = app(&oracle, 1.0);
    let document = app.document().clone();
    let video = video(&app, &document.body());
    let source = VideoSource::new();
    video.set_src_object(Some(&source)).unwrap();
    let log = Rc::new(RefCell::new(Vec::new()));
    let frames = log.clone();
    document.request_animation_frame(move |now| {
        frames.borrow_mut().push(("frame", now));
    });
    let shown = Rc::new(RefCell::new(Value::Null));
    let (videos, data) = (log.clone(), shown.clone());
    video.request_video_frame_callback(move |now, frame| {
        videos.borrow_mut().push(("video", now));
        *data.borrow_mut() = json!([frame.width, frame.height, frame.presented_frames]);
    });
    source.push(frame(&oracle, "wide"));
    app.advance_frame(16.0).unwrap();
    let log = log.borrow();
    let expected = &oracle["callbacks"];
    let order: Vec<_> = log.iter().map(|(name, _)| *name).collect();
    assert_eq!(json!(order), expected["order"]);
    assert_eq!(json!(log[0].1 == log[1].1), expected["same_time"]);
    assert_eq!(
        *shown.borrow(),
        json!([expected["width"], expected["height"], expected["presented"]])
    );
}

#[test]
fn a_canvas_draws_what_chromium_draws() {
    let oracle = oracle();
    let app = app(&oracle, 1.0);
    let body = app.document().body();
    let source = VideoSource::new();
    source.push(frame(&oracle, "wide"));
    for state in ["empty", "poster", "frame"] {
        let video = video(&app, &body);
        if state == "poster" {
            let poster = oracle["poster"].as_str().unwrap();
            video.element().set_attribute("poster", poster).unwrap();
        } else if state == "frame" {
            video.set_src_object(Some(&source)).unwrap();
        }
        settle(&app);
        let canvas = HtmlCanvasElement::create(app.document()).unwrap();
        canvas.set_width(16).unwrap();
        canvas.set_height(9).unwrap();
        let context = canvas
            .get_context_2d(CanvasRenderingContext2dSettings::default())
            .unwrap()
            .unwrap();
        context.set_fill_style("rgb(1, 2, 3)");
        context.fill_rect(0.0, 0.0, 16.0, 9.0);
        let drawn = context.draw_image(video.element(), 0.0, 0.0);
        let error = drawn.err().map_or("", |error| error.name());
        let data = context.get_image_data(0, 0, 16, 9).unwrap();
        assert_eq!(
            json!({"pixels": data.data(), "error": error}),
            oracle["drawn"][state],
            "{state}"
        );
    }
}

/// The selection stays, and none starts, whatever the element shows.
#[test]
fn a_press_selects_what_it_selects_in_chromium() {
    let oracle = oracle();
    let press = &oracle["press"];
    let source = VideoSource::new();
    source.push(frame(&oracle, "wide"));
    let mut ours = json!({});
    for state in ["empty", "poster", "frame"] {
        for (name, points) in press["points"].as_object().unwrap() {
            let app = app(&oracle, 1.0);
            let document = app.document();
            let body = document.body();
            body.set_attribute("style", "margin: 0").unwrap();
            let line = |text: &str| {
                let line = Element::create(document, "p").unwrap();
                let style = "margin: 0; font: 20px/30px monospace";
                line.set_attribute("style", style).unwrap();
                line.set_text(text).unwrap();
                body.append_child(&line).unwrap();
                line
            };
            let above = line("one two");
            let video = video(&app, &body);
            let style = "display: block; width: 120px; height: 90px";
            video.element().set_attribute("style", style).unwrap();
            if state == "poster" {
                let poster = oracle["poster"].as_str().unwrap();
                video.element().set_attribute("poster", poster).unwrap();
            } else if state == "frame" {
                video.set_src_object(Some(&source)).unwrap();
            }
            line("three");
            settle(&app);
            let text = above.child_nodes().unwrap().remove(0);
            let selection = document.selection();
            selection
                .set_base_and_extent(text.clone(), 0, text, 3)
                .unwrap();
            let points = points.as_array().unwrap();
            let at = |index: usize| [0, 1].map(|at| points[index][at].as_f64().unwrap() as f32);
            let send = |kind, [x, y]: [f32; 2]| {
                let input = PointerInput::mouse(kind, x, y).with_button(MouseButton::Main);
                let input = match kind {
                    PointerInputKind::Move => PointerInput::mouse(kind, x, y),
                    _ => input.with_click_count(1),
                };
                document.dispatch_pointer_input(input).unwrap();
            };
            send(PointerInputKind::Down, at(0));
            for index in 1..points.len() {
                send(PointerInputKind::Move, at(index));
            }
            send(PointerInputKind::Up, at(points.len() - 1));
            ours[state][name] = json!(selection.text().unwrap());
        }
    }
    assert_eq!(ours, press["selected"]);
}

#[test]
fn the_box_has_chromiums_size() {
    let oracle = oracle();
    let cases = oracle["boxes"]["cases"].as_array().unwrap();
    let source = VideoSource::new();
    source.push(frame(&oracle, "large"));
    let mut wrong = Vec::new();
    let mut gaps = Vec::new();
    for state in ["empty", "poster", "frame"] {
        let sizes = oracle["boxes"]["sizes"][state].as_array().unwrap();
        for (index, (case, size)) in cases.iter().zip(sizes).enumerate() {
            let app = app(&oracle, 1.0);
            let parent = Element::create(app.document(), "div").unwrap();
            let style = case[0].as_str().unwrap();
            parent.set_attribute("style", style).unwrap();
            app.document().body().append_child(&parent).unwrap();
            let video = video(&app, &parent);
            let element = video.element();
            for (name, value) in case[1].as_object().unwrap() {
                element
                    .set_attribute(name, value.as_str().unwrap())
                    .unwrap();
            }
            let style = case[2].as_str().unwrap();
            element.set_attribute("style", style).unwrap();
            if state != "empty" {
                let poster = oracle["poster"].as_str().unwrap();
                element.set_attribute("poster", poster).unwrap();
            }
            if state == "frame" {
                video.set_src_object(Some(&source)).unwrap();
            }
            settle(&app);
            let rect = element.bounding_rect().unwrap().unwrap();
            let ours = [f64::from(rect.width), f64::from(rect.height)];
            let theirs = [0, 1].map(|index| size[index].as_f64().unwrap());
            if BOX_GAPS.contains(&(state, index, ours)) {
                assert_ne!(ours, theirs);
                gaps.push((state, index, ours));
            } else if ours != theirs {
                wrong.push(format!("{state} {case}: {ours:?}, not {theirs:?}"));
            }
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
    assert_eq!(gaps, BOX_GAPS);
}

/// The difference of two pictures by cell of the scene: how many pixels, and
/// the largest one of a channel. A pixel belongs to the cell its place in the
/// grid of `scene` in the capture script says.
fn compare(ours: &Bitmap, path: PathBuf, scale: f64) -> BTreeMap<usize, (usize, u8)> {
    let file = std::io::BufReader::new(std::fs::File::open(path).unwrap());
    let mut reader = png::Decoder::new(file).read_info().unwrap();
    let mut data = vec![0; reader.output_buffer_size().unwrap()];
    let info = reader.next_frame(&mut data).unwrap();
    assert_eq!((info.width, info.height), (ours.width(), ours.height()));
    let channels = info.color_type.samples();
    let mut cells = BTreeMap::new();
    let rows = ours.pixels().chunks(ours.stride());
    for (y, (ours, theirs)) in rows.zip(data.chunks(info.line_size)).enumerate() {
        let pixels = ours.chunks_exact(4).zip(theirs.chunks_exact(channels));
        for (x, (a, b)) in pixels.enumerate() {
            let difference = (0..3).map(|at| a[at].abs_diff(b[at])).max().unwrap();
            if difference > 0 {
                // The cells start at 10, every 97 and 96 pixels.
                let column = ((x as f64 / scale - 6.0) / 97.0) as usize;
                let row = ((y as f64 / scale - 4.0) / 96.0) as usize;
                let cell = column.min(3) + 4 * row.min(2);
                let (count, largest) = cells.entry(cell).or_insert((0, 0));
                *count += 1;
                *largest = difference.max(*largest);
            }
        }
    }
    cells
}

#[test]
fn the_pixels_are_chromiums() {
    let oracle = oracle();
    let mut found = BTreeMap::new();
    for (scene, cells) in oracle["scenes"].as_object().unwrap() {
        for (index, name) in SCALES.into_iter().enumerate() {
            let scale = name.parse().unwrap();
            let app = app(&oracle, scale);
            let body = app.document().body();
            body.set_attribute("style", "margin: 0; background: white")
                .unwrap();
            for cell in cells.as_array().unwrap() {
                let video = video(&app, &body);
                let style = cell[0].as_str().unwrap();
                video.element().set_attribute("style", style).unwrap();
                if let Some(name) = cell[1].as_str() {
                    let source = VideoSource::new();
                    source.push(frame(&oracle, name));
                    video.set_src_object(Some(&source)).unwrap();
                } else {
                    let poster = oracle["poster"].as_str().unwrap();
                    video.element().set_attribute("poster", poster).unwrap();
                }
            }
            settle(&app);
            let bitmap = app.render(RenderOptions { time_ms: 100.0 }).unwrap();
            let name = format!("{scene}-{name}.png");
            if let Some(folder) = std::env::var_os("DIV_KEEP_FRAMES") {
                let path = PathBuf::from(folder).join(&name);
                app.render_png_to(100.0, path).unwrap();
            }
            let path = fixture().join("chromium-linux").join(&name);
            for (cell, difference) in compare(&bitmap, path, scale) {
                let scales = found.entry((scene.clone(), cell)).or_insert([(0, 0); 4]);
                scales[index] = difference;
            }
        }
    }
    let samples = if cfg!(target_arch = "aarch64") {
        arm_video::SAMPLES
    } else {
        &[]
    };
    let listed: BTreeMap<_, _> = GAPS
        .iter()
        .chain(samples)
        .map(|(scene, cell, scales, _)| (((*scene).to_owned(), *cell), *scales))
        .collect();
    for (cell, scales) in &found {
        if listed.get(cell) != Some(scales) {
            println!("{cell:?}: {scales:?}, and {:?} is listed", listed.get(cell));
        }
    }
    assert!(found == listed, "the list of differences is out of date");
}
