//! `<video>` with frames from the application against pinned Chromium 147:
//! the events, the order of the callbacks, what a canvas draws of it, the
//! size of its box, and its pixels at four device scales.
//!
//! `tests/fidelity/fixtures/video-frames-v1` comes from
//! `tools/qualification/capture_video_frames_oracle.py`, whose page feeds raw
//! RGBA frames to the element. A scene that differs is in `GAPS`, with the
//! number of its pixels and the largest difference of a channel; the test
//! fails when that list is out of date in either direction.
#![cfg(feature = "testing")]

use div::prelude::*;
use div::video::{HtmlVideoElement, VideoFrame, VideoReadyState, VideoSource};
use div::{Bitmap, CanvasRenderingContext2dSettings, HtmlCanvasElement};
use serde_json::{json, Value};
use std::cell::RefCell;
use std::path::PathBuf;
use std::rc::Rc;

/// What Chrome fires for a stream of frames and Div does too. The others
/// (`durationchange`, `canplay`, `play` and so on) are about a player.
const EVENTS: [&str; 8] = [
    "abort",
    "emptied",
    "loadstart",
    "resize",
    "loadedmetadata",
    "loadeddata",
    "ended",
    "error",
];

/// Scene and scale, the pixels that differ, the largest difference, why.
const GAPS: &[(&str, &str, usize, u8, &str)] = &[];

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
        let listener = video.element().on(name, move |event| {
            assert!(!event.bubbles() && !event.cancelable(), "{name}");
            log.borrow_mut().push(name);
        });
        listener.unwrap();
    }
    let (first, second) = (VideoSource::new(), VideoSource::new());
    for step in oracle["events"].as_array().unwrap() {
        let name = step["name"].as_str().unwrap();
        match name {
            "source" => video.set_src_object(Some(&first)).unwrap(),
            "frame" | "same size" => first.push(frame(&oracle, "wide")),
            "other size" => first.push(frame(&oracle, "tall")),
            "replaced" => video.set_src_object(Some(&second)).unwrap(),
            "frame of the other" => second.push(frame(&oracle, "wide")),
            "end" => second.end(),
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
        let fired: Vec<_> = step["events"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|event| EVENTS.contains(&event.as_str().unwrap()))
            .cloned()
            .collect();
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
        canvas.set_width(1).unwrap();
        canvas.set_height(1).unwrap();
        let context = canvas
            .get_context_2d(CanvasRenderingContext2dSettings::default())
            .unwrap()
            .unwrap();
        context.set_fill_style("rgb(1, 2, 3)");
        context.fill_rect(0.0, 0.0, 1.0, 1.0);
        let drawn = context.draw_image(video.element(), 0.0, 0.0);
        let error = drawn.err().map_or("", |error| error.name());
        let data = context.get_image_data(0, 0, 1, 1).unwrap();
        assert_eq!(
            json!({"pixel": data.data(), "error": error}),
            oracle["drawn"][state],
            "{state}"
        );
    }
}

#[test]
fn the_box_has_chromiums_size() {
    let oracle = oracle();
    let cases = oracle["boxes"]["cases"].as_array().unwrap();
    let source = VideoSource::new();
    source.push(frame(&oracle, "large"));
    let mut wrong = Vec::new();
    for state in ["empty", "poster", "frame"] {
        for (case, size) in cases
            .iter()
            .zip(oracle["boxes"]["sizes"][state].as_array().unwrap())
        {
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
            if ours != theirs {
                wrong.push(format!("{state} {case}: {ours:?}, not {theirs:?}"));
            }
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// The number of pixels that differ and the largest difference of a channel.
fn compare(ours: &Bitmap, path: PathBuf) -> (usize, u8) {
    let file = std::io::BufReader::new(std::fs::File::open(path).unwrap());
    let mut reader = png::Decoder::new(file).read_info().unwrap();
    let mut data = vec![0; reader.output_buffer_size().unwrap()];
    let info = reader.next_frame(&mut data).unwrap();
    assert_eq!((info.width, info.height), (ours.width(), ours.height()));
    let channels = info.color_type.samples();
    let (mut count, mut largest) = (0, 0);
    let rows = ours.pixels().chunks(ours.stride());
    for (ours, theirs) in rows.zip(data.chunks(info.line_size)) {
        for (a, b) in ours.chunks_exact(4).zip(theirs.chunks_exact(channels)) {
            let difference = (0..3).map(|at| a[at].abs_diff(b[at])).max().unwrap();
            count += usize::from(difference > 0);
            largest = largest.max(difference);
        }
    }
    (count, largest)
}

#[test]
fn the_pixels_are_chromiums() {
    let oracle = oracle();
    let mut found = Vec::new();
    for (scene, cells) in oracle["scenes"].as_object().unwrap() {
        for scale in ["1", "1.25", "1.5", "2"] {
            let app = app(&oracle, scale.parse().unwrap());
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
            let name = format!("{scene}-{scale}.png");
            if let Some(folder) = std::env::var_os("DIV_KEEP_FRAMES") {
                let path = PathBuf::from(folder).join(&name);
                app.render_png_to(100.0, path).unwrap();
            }
            let path = fixture().join("chromium-linux").join(&name);
            let (count, largest) = compare(&bitmap, path);
            if count > 0 {
                println!("{name}: {count} pixels, up to {largest}");
                found.push((scene.clone(), scale, count, largest));
            }
        }
    }
    let listed: Vec<_> = GAPS
        .iter()
        .map(|(scene, scale, count, largest, _)| ((*scene).to_owned(), *scale, *count, *largest))
        .collect();
    assert_eq!(found, listed);
}
