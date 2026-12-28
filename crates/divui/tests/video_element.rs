//! `<video>` in an application: sources from `view!` and other threads,
//! posters, copies, removal, errors and callbacks. What it has in common with
//! the web is checked against Chromium in `video_oracle.rs`.
#![cfg(feature = "testing")]

use div::prelude::*;
use div::testing::TestApp;
use div::video::{
    HtmlVideoElement, MediaErrorCode, VideoFrame, VideoPlaybackQuality, VideoReadyState,
    VideoSource,
};
use div::Image;
use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::time::Duration;

/// A frame of one color.
fn plain(width: u32, height: u32, [red, green, blue]: [u8; 3]) -> VideoFrame {
    let pixels = [red, green, blue, 255].repeat((width * height) as usize);
    VideoFrame::rgba(width, height, &pixels).unwrap()
}

const RED: [u8; 3] = [200, 0, 0];
const GREEN: [u8; 3] = [0, 150, 0];
const BLUE: [u8; 3] = [0, 0, 220];

fn picture(color: &str) -> Image {
    let text = format!(
        r#"<svg xmlns="http://www.w3.org/2000/svg" width="60" height="30"><rect width="60" height="30" fill="{color}"/></svg>"#
    );
    Image::from_bytes(text.into_bytes()).unwrap()
}

fn video(app: &TestApp, id: &str) -> HtmlVideoElement {
    HtmlVideoElement::from_element(&app.by_id(id)).expect("a <video>")
}

/// The color in the middle of an element.
fn middle(app: &TestApp, id: &str) -> [u8; 3] {
    let at = app.center_of(&app.by_id(id));
    let bitmap = app.document().render_to_bitmap().unwrap();
    let start = at.y as usize * bitmap.stride() + at.x as usize * 4;
    bitmap.pixels()[start..start + 3].try_into().unwrap()
}

fn size(app: &TestApp, id: &str) -> (f32, f32) {
    let rect = app.by_id(id).bounding_rect().unwrap().unwrap();
    (rect.width, rect.height)
}

fn window() -> TestApp {
    TestApp::new(LogicalSize::new(400.0, 300.0))
}

#[test]
fn a_view_shows_the_poster_and_then_the_newest_frame() {
    let source = VideoSource::new();
    let shown = source.clone();
    let names = Rc::new(RefCell::new(Vec::new()));
    let log = names.clone();
    let mut app = window().mount(move || {
        let on = move |name: &'static str| {
            let log = log.clone();
            move |_: &Event| log.borrow_mut().push(name)
        };
        // Neither the source nor the picture is kept by the application.
        view! {
            <video
                id="film"
                src={shown}
                poster={picture("rgb(0, 150, 0)")}
                on:loadedmetadata={on("loadedmetadata")}
                on:ended={on("ended")}
            ></video>
        }
    });
    app.advance_frame(16.0);
    assert_eq!(size(&app, "film"), (60.0, 30.0));
    assert_eq!(middle(&app, "film"), GREEN);
    let film = video(&app, "film");
    assert_eq!(film.ready_state(), VideoReadyState::HaveNothing);
    assert_eq!((film.video_width(), film.frame().is_none()), (0, true));

    let decoder = std::thread::spawn(move || {
        decoder_pushes(&source);
        source.end();
    });
    decoder.join().unwrap();
    assert!(app.document().has_new_video_frame());
    app.advance_frame(16.0);
    app.run_until_idle();
    assert!(!app.document().has_new_video_frame());
    assert_eq!(size(&app, "film"), (80.0, 40.0));
    assert_eq!(middle(&app, "film"), BLUE);
    assert_eq!(*names.borrow(), ["loadedmetadata", "ended"]);
    assert_eq!((film.video_width(), film.video_height()), (80, 40));
    assert_eq!(film.current_time(), 0.5);
    assert!(film.ended());
    let quality = film.video_playback_quality();
    assert_eq!(quality.total_video_frames, 3);
    assert_eq!(quality.dropped_video_frames, 2);
}

fn decoder_pushes(source: &VideoSource) {
    source.push(plain(80, 40, RED));
    source.push(plain(80, 40, GREEN));
    source.push(plain(80, 40, BLUE).with_timestamp(Duration::from_millis(500)));
}

#[test]
fn a_frame_from_another_thread_arrives_while_the_app_waits() {
    let source = VideoSource::new();
    let shown = source.clone();
    let mut app = window().mount(move || view! { <video id="film" src={&shown}></video> });
    let decoder = std::thread::spawn(move || {
        for color in [RED, GREEN, BLUE] {
            source.push(plain(8, 8, color));
            std::thread::sleep(Duration::from_millis(5));
        }
    });
    app.wait_for(|app| {
        video(app, "film")
            .video_playback_quality()
            .total_video_frames
            == 3
    });
    decoder.join().unwrap();
    assert_eq!(middle(&app, "film"), BLUE);
}

#[test]
fn a_new_frame_of_the_same_size_only_paints() {
    let source = VideoSource::new();
    source.push(plain(40, 40, RED));
    let shown = source.clone();
    let mut app = window().mount(move || view! { <video id="film" src={&shown}></video> });
    app.advance_frame(16.0);
    assert_eq!(middle(&app, "film"), RED);
    source.push(plain(40, 40, GREEN));
    app.advance_frame(16.0);
    assert_eq!(middle(&app, "film"), GREEN);
    // A frame of another size changes the box.
    source.push(plain(90, 20, BLUE));
    app.advance_frame(16.0);
    assert_eq!(size(&app, "film"), (90.0, 20.0));
    assert_eq!(middle(&app, "film"), BLUE);
}

#[test]
fn elements_and_windows_share_a_source() {
    let source = VideoSource::new();
    let views = [source.clone(), source.clone()];
    let [mut first, mut second] = views.map(|source| {
        window().mount(move || {
            view! {
                <div>
                    <video id="one" src={&source}></video>
                    <video id="two" src={&source}></video>
                </div>
            }
        })
    });
    source.push(plain(20, 20, RED));
    for app in [&mut first, &mut second] {
        app.advance_frame(16.0);
        assert_eq!(middle(app, "one"), RED);
        assert_eq!(middle(app, "two"), RED);
    }
    // One that comes later shows the newest frame, and has missed none.
    let late = HtmlVideoElement::create(first.document()).unwrap();
    late.element().set_attribute("id", "late").unwrap();
    first
        .document()
        .body()
        .append_child(late.element())
        .unwrap();
    source.push(plain(20, 20, GREEN));
    late.set_src_object(Some(&source)).unwrap();
    assert_eq!(late.src_object(), Some(source));
    first.advance_frame(16.0);
    assert_eq!(middle(&first, "late"), GREEN);
    let quality = late.video_playback_quality();
    assert_eq!(quality.total_video_frames, 1);
    assert_eq!(quality.dropped_video_frames, 0);
}

#[test]
fn a_copy_shows_the_source_its_attribute_names() {
    let source = VideoSource::new();
    source.push(plain(20, 20, RED));
    let shown = source.clone();
    let mut app = window().mount(move || view! { <video id="film" src={&shown}></video> });
    app.advance_frame(16.0);
    let copy = app.by_id("film").clone_subtree().unwrap();
    copy.set_attribute("id", "copy").unwrap();
    app.document().body().append_child(&copy).unwrap();
    app.advance_frame(16.0);
    assert_eq!(middle(&app, "copy"), RED);

    // `srcObject` is no attribute, so a copy does not have it.
    let film = video(&app, "film");
    app.by_id("film").remove_attribute("src").unwrap();
    film.set_src_object(Some(&source)).unwrap();
    app.advance_frame(16.0);
    let empty = app.by_id("film").clone_subtree().unwrap();
    empty.set_attribute("id", "empty").unwrap();
    app.document().body().append_child(&empty).unwrap();
    app.advance_frame(16.0);
    assert_eq!(size(&app, "empty"), (300.0, 150.0));
    assert!(video(&app, "empty").frame().is_none());
    assert_eq!(middle(&app, "film"), RED);
}

#[test]
fn an_element_that_is_removed_lets_go_of_its_source() {
    let source = VideoSource::new();
    let url = source.url().to_owned();
    source.push(plain(20, 20, RED));
    let app = window().mount(|| view! { <div id="page"></div> });
    let page = app.by_id("page");
    let film = HtmlVideoElement::create(app.document()).unwrap();
    page.append_child(film.element()).unwrap();
    film.element().set_attribute("src", &url).unwrap();
    drop(source);
    // The element keeps the source while it shows it.
    let other = HtmlVideoElement::create(app.document()).unwrap();
    page.append_child(other.element()).unwrap();
    other.element().set_attribute("src", &url).unwrap();
    assert_eq!(other.error(), None);
    other.element().remove().unwrap();
    film.element().remove().unwrap();
    let late = HtmlVideoElement::create(app.document()).unwrap();
    late.element().set_attribute("src", &url).unwrap();
    let error = late.error().expect("nothing has the source any more");
    assert_eq!(error.code, MediaErrorCode::SrcNotSupported);
}

#[test]
fn a_source_that_fails_keeps_its_last_frame() {
    let source = VideoSource::new();
    let shown = source.clone();
    let failed = Rc::new(Cell::new(0));
    let count = failed.clone();
    let mut app = window().mount(move || {
        view! {
            <video id="film" src={&shown} on:error={move |_: &Event| count.set(count.get() + 1)}>
            </video>
        }
    });
    source.push(plain(20, 20, RED));
    source.fail("the file is cut off");
    source.push(plain(20, 20, GREEN));
    app.advance_frame(16.0);
    app.run_until_idle();
    assert_eq!(failed.get(), 1);
    assert_eq!(middle(&app, "film"), RED);
    let error = video(&app, "film").error().unwrap();
    assert_eq!(error.code, MediaErrorCode::Decode);
    assert_eq!(error.message, "the file is cut off");
}

#[test]
fn frames_after_the_end_play_again() {
    let source = VideoSource::new();
    let shown = source.clone();
    let ended = Rc::new(Cell::new(0));
    let count = ended.clone();
    let mut app = window().mount(move || {
        view! {
            <video id="film" src={&shown} on:ended={move |_: &Event| count.set(count.get() + 1)}>
            </video>
        }
    });
    for round in 1..=3 {
        source.push(plain(20, 20, RED));
        source.end();
        app.advance_frame(16.0);
        app.run_until_idle();
        assert_eq!(ended.get(), round);
        assert!(video(&app, "film").ended());
    }
    source.push(plain(20, 20, GREEN));
    app.advance_frame(16.0);
    assert!(!video(&app, "film").ended());
}

#[test]
fn a_minimized_window_still_hears_of_the_end() {
    let source = VideoSource::new();
    let shown = source.clone();
    let names = Rc::new(RefCell::new(Vec::new()));
    let log = names.clone();
    let mut app = window().mount(move || {
        let on = move |name: &'static str| {
            let log = log.clone();
            move |_: &Event| log.borrow_mut().push(name)
        };
        view! {
            <video id="film" src={&shown} on:loadeddata={on("loadeddata")} on:ended={on("ended")}>
            </video>
        }
    });
    let film = video(&app, "film");
    let called = Rc::new(Cell::new(0));
    let count = called.clone();
    film.request_video_frame_callback(move |_, _| count.set(count.get() + 1));
    app.advance_frame(16.0);
    app.set_visibility_state(div::VisibilityState::Hidden);
    // Nothing is drawn from here on.
    source.push(plain(20, 20, RED));
    source.end();
    assert!(app.document().has_pending_events().unwrap());
    app.run_until_idle();
    assert_eq!(*names.borrow(), ["loadeddata", "ended"]);
    assert!(film.ended());
    assert_eq!(called.get(), 0, "no frame has shown the picture");
    app.set_visibility_state(div::VisibilityState::Visible);
    app.advance_frame(16.0);
    assert_eq!(middle(&app, "film"), RED);
    source.push(plain(20, 20, GREEN));
    app.advance_frame(16.0);
    assert_eq!(called.get(), 1);
}

#[test]
fn a_callback_runs_once_for_a_new_frame_and_can_ask_again() {
    fn follow(film: &HtmlVideoElement, times: Rc<RefCell<Vec<(f64, u64)>>>) {
        let next = film.clone();
        film.request_video_frame_callback(move |_, frame| {
            times
                .borrow_mut()
                .push((frame.media_time, frame.presented_frames));
            follow(&next, times);
        });
    }
    let source = VideoSource::new();
    let shown = source.clone();
    let mut app = window().mount(move || view! { <video id="film" src={&shown}></video> });
    let film = video(&app, "film");
    let times = Rc::new(RefCell::new(Vec::new()));
    follow(&film, times.clone());
    let cancelled = film.request_video_frame_callback(|_, _| panic!("it was cancelled"));
    film.cancel_video_frame_callback(cancelled);
    app.advance_frame(16.0);
    assert!(times.borrow().is_empty(), "there is no frame yet");
    for second in 1..=2 {
        source.push(plain(20, 20, RED).with_timestamp(Duration::from_secs(second)));
        app.advance_frame(16.0);
        app.advance_frame(16.0);
    }
    assert_eq!(*times.borrow(), [(1.0, 1), (2.0, 2)]);
}

#[test]
fn an_element_without_a_source_is_quiet() {
    let app = window().mount(|| view! { <video id="film"></video> });
    let film = video(&app, "film");
    assert_eq!(size(&app, "film"), (300.0, 150.0));
    assert_eq!(film.src_object(), None);
    assert_eq!(film.error(), None);
    assert!(!film.ended());
    assert_eq!(
        film.video_playback_quality(),
        VideoPlaybackQuality::default()
    );
    assert!(HtmlVideoElement::from_element(&app.document().body()).is_none());
}

#[test]
fn what_is_inside_is_for_browsers_without_video() {
    // The HTML Standard, "The video element": such content is not shown.
    let mut app = window().mount(|| {
        view! {
            <video id="film" style:background-color="rgb(200, 0, 0)">
                <div style="width: 390px; height: 290px; background: rgb(0, 0, 220)">"Old"</div>
            </video>
        }
    });
    app.advance_frame(16.0);
    assert_eq!(size(&app, "film"), (300.0, 150.0));
    assert_eq!(middle(&app, "film"), RED);
}

#[test]
fn a_picture_keeps_its_shape_without_a_style_sheet() {
    // `TestApp` starts without the browser's style sheet. The rule is in the
    // HTML Standard, 15.4.1.
    let source = VideoSource::new();
    source.push(plain(20, 20, RED));
    let mut app = window().mount(move || {
        view! {
            <video id="film" src={&source} style="display: block; width: 90px; height: 30px">
            </video>
        }
    });
    app.advance_frame(16.0);
    let bitmap = app.document().render_to_bitmap().unwrap();
    let row: Vec<_> = [15, 45, 75]
        .map(|x| bitmap.pixels()[15 * bitmap.stride() + x * 4 + 1])
        .into();
    assert_eq!(row, [255, 0, 255]);
}

#[test]
fn a_poster_can_change_and_go() {
    let mut app = window().mount(|| view! { <video id="film"></video> });
    let film = video(&app, "film");
    film.set_poster(&picture("rgb(200, 0, 0)")).unwrap();
    app.advance_frame(16.0);
    assert_eq!(middle(&app, "film"), RED);
    film.set_poster(&picture("rgb(0, 0, 220)")).unwrap();
    app.advance_frame(16.0);
    assert_eq!(middle(&app, "film"), BLUE);
    film.element().remove_attribute("poster").unwrap();
    app.advance_frame(16.0);
    assert_eq!(size(&app, "film"), (300.0, 150.0));
    assert_eq!(middle(&app, "film"), [255; 3]);
}
