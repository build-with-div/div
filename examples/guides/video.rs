//! Video: show the frames of your own decoder in a `<video>`.

use std::thread;
use std::time::{Duration, Instant};

use div::prelude::*;
use div::testing::TestApp;
use div::video::{HtmlVideoElement, VideoFrame, VideoSource};

const WIDTH: u32 = 160;
const HEIGHT: u32 = 90;

/// Stands for a decoder: a white bar that moves over blue.
fn decode(number: u32) -> Vec<u8> {
    let mut pixels = Vec::with_capacity((WIDTH * HEIGHT * 4) as usize);
    for _ in 0..HEIGHT {
        for x in 0..WIDTH {
            let bar = x / 10 == number % (WIDTH / 10);
            pixels.extend(if bar { [255; 4] } else { [37, 99, 235, 255] });
        }
    }
    pixels
}

/// Plays `count` frames on a thread of its own, each when it is due.
fn play(source: VideoSource, count: u32, pause: Duration) {
    thread::spawn(move || {
        let start = Instant::now();
        for number in 0..count {
            let due = pause * number;
            thread::sleep(due.saturating_sub(start.elapsed()));
            match VideoFrame::rgba(WIDTH, HEIGHT, &decode(number)) {
                Ok(frame) => source.push(frame.with_timestamp(due)),
                Err(error) => return source.fail(error.to_string()),
            }
        }
        source.end();
    });
}

fn player(source: VideoSource) -> ViewNode {
    let status = create_signal("Loading");
    view! {
        <div>
            <video
                id="film"
                src={source}
                style:display="block"
                style:width="320px"
                style:border-radius="12px"
                on:loadeddata={move |_| status.set("Playing")}
                on:ended={move |_| status.set("The end")}
                on:error={move |event: &Event| {
                    let video = event.target().and_then(|video| HtmlVideoElement::from_element(&video));
                    if let Some(error) = video.and_then(|video| video.error()) {
                        eprintln!("{}", error.message);
                    }
                    status.set("The video cannot be played");
                }}
            ></video>
            <p id="status">{move || status.get()}</p>
        </div>
    }
}

#[test]
fn the_film_plays_to_its_end() {
    let source = VideoSource::new();
    let mut app = TestApp::new(LogicalSize::new(400.0, 300.0)).mount({
        let source = source.clone();
        move || player(source)
    });
    assert!(app.find_text("Loading").is_some());
    play(source, 5, Duration::from_millis(1));
    app.wait_for(|app| app.find_text("The end").is_some());
    let film = HtmlVideoElement::from_element(&app.by_id("film")).expect("a <video>");
    assert_eq!(film.current_time(), 0.004);
    // 160 by 90 pixels in a box that is 320 wide.
    let rect = app.by_id("film").bounding_rect().unwrap().unwrap();
    assert_eq!((rect.width, rect.height), (320.0, 180.0));
}
