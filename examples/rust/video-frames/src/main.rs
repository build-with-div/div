//! Video frames: a film in a `<video>`, with a player of the application's
//! own.
//!
//! Div has no video decoder. A thread of this program makes the frames, in
//! [`clip`], and pushes each one when it is due, in [`player`]. The page
//! shows them, and its buttons send commands to that thread.
//!
//! With the `linux` or `windows` feature it opens a window; without one it
//! renders `video-frames.png` headlessly.
//!
//! Original work.

// A release build with a window opens no console on Windows.
#![cfg_attr(
    all(feature = "windows", not(debug_assertions)),
    windows_subsystem = "windows"
)]

mod clip;
mod player;

use div::prelude::*;
use div::video::{HtmlVideoElement, VideoSource};
use div::Image;
use player::Command;

/// The window's size in CSS pixels.
const SIZE: (f64, f64) = (720.0, 520.0);

/// What the film shows before it starts.
const POSTER: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" width="320" height="180" viewBox="0 0 320 180">
  <rect width="320" height="180" fill="#1e293b"/>
  <circle cx="160" cy="90" r="34" fill="#f8fafc"/>
  <path d="M150 72 L178 90 L150 108 Z" fill="#1e293b"/>
</svg>"##;

const FITS: [&str; 3] = ["contain", "cover", "fill"];

fn application_view() -> ViewNode {
    let source = VideoSource::new();
    let player = player::start(source.clone());
    let film = create_node_ref();
    let playing = create_signal(false);
    let time = create_signal(0.0);
    let fit = create_signal(FITS[0]);
    let poster = Image::from_bytes(POSTER.as_bytes()).expect("the poster is an image");

    // The clock under the film follows the frames that are really shown.
    create_effect(move || {
        if let Some(film) = film
            .get()
            .and_then(|film: Element| HtmlVideoElement::from_element(&film))
        {
            follow(&film, time);
        }
    });

    let send = move |command| {
        // The player only stops when this page is gone.
        let _ = player.send(command);
    };
    let restart = send.clone();
    view! {
        <main
            style:height="100vh"
            style:box-sizing="border-box"
            style:padding="24px"
            style:display="flex"
            style:flex-direction="column"
            style:gap="12px"
            style:font-family="sans-serif"
            style:font-size="14px"
            style:color="#e2e8f0"
            style:background-color="#0f172a"
        >
            <video
                id="film"
                ref={film}
                src={source}
                poster={poster}
                aria-label="A day at sea"
                style:flex="1"
                style:min-height="0"
                style:border-radius="16px"
                style:background-color="#020617"
                style:object-fit={move || fit.get()}
                on:ended={move |_| playing.set(false)}
            ></video>
            <div style:display="flex" style:align-items="center" style:gap="8px">
                <button
                    id="play"
                    on:click={move |_| {
                        let play = !playing.get();
                        playing.set(play);
                        send(if play { Command::Play } else { Command::Pause });
                    }}
                >
                    {if playing.get() { "Pause" } else { "Play" }}
                </button>
                <button id="restart" on:click={move |_| restart(Command::Seek(0))}>"From the start"</button>
                <button
                    id="fit"
                    on:click={move |_| {
                        let at = FITS.iter().position(|name| *name == fit.get());
                        fit.set(FITS[at.map_or(0, |at| (at + 1) % FITS.len())]);
                    }}
                >
                    {format!("Fit: {}", fit.get())}
                </button>
                <span id="time" style:margin-left="auto">
                    {format!("{:.1} s", time.get())}
                </span>
            </div>
        </main>
    }
}

/// Writes the time of every frame that is shown to `time`.
fn follow(film: &HtmlVideoElement, time: Signal<f64>) {
    let next = film.element().downgrade();
    film.request_video_frame_callback(move |_, frame| {
        time.set(frame.media_time);
        if let Some(film) = next
            .upgrade()
            .and_then(|film| HtmlVideoElement::from_element(&film))
        {
            follow(&film, time);
        }
    });
}

#[cfg(any(feature = "linux", feature = "macos", feature = "windows"))]
fn main() -> Result<(), Error> {
    App::builder()
        .title("Video frames")
        .size(LogicalSize::new(SIZE.0, SIZE.1))
        .build()?
        .run(application_view)
}

#[cfg(not(any(feature = "linux", feature = "macos", feature = "windows")))]
fn main() -> Result<(), Error> {
    let mut app = HeadlessApp::new(ViewportMetrics::from_logical_size(SIZE.0, SIZE.1, 1.0)?)?;
    app.mount(application_view)?;
    app.render_png_to(16.0, "video-frames.png")?;
    println!("Rendered video-frames.png");
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use div::testing::TestApp;

    fn window() -> TestApp {
        TestApp::new(LogicalSize::new(SIZE.0, SIZE.1)).mount(application_view)
    }

    fn film(app: &TestApp) -> HtmlVideoElement {
        HtmlVideoElement::from_element(&app.by_id("film")).expect("a <video>")
    }

    /// The color at a pixel of the film's own size, in the middle of the box.
    fn color(app: &TestApp, x: f32, y: f32) -> [u8; 3] {
        let rect = app.by_id("film").bounding_rect().unwrap().unwrap();
        // `contain`: the whole film as large as it fits.
        let scale = (rect.width / clip::WIDTH as f32).min(rect.height / clip::HEIGHT as f32);
        let left = rect.x + (rect.width - clip::WIDTH as f32 * scale) / 2.0;
        let top = rect.y + (rect.height - clip::HEIGHT as f32 * scale) / 2.0;
        let bitmap = app.document().render_to_bitmap().unwrap();
        let (x, y) = ((left + x * scale) as usize, (top + y * scale) as usize);
        let at = y * bitmap.stride() + x * 4;
        bitmap.pixels()[at..at + 3].try_into().unwrap()
    }

    #[test]
    fn the_poster_is_there_until_the_film_starts() {
        let mut app = window();
        app.advance_frame(16.0);
        assert_eq!(film(&app).video_width(), 0);
        // The dark triangle and the light circle of the poster.
        assert_eq!(color(&app, 158.0, 90.0), [0x1e, 0x29, 0x3b]);
        assert_eq!(color(&app, 135.0, 90.0), [0xf8, 0xfa, 0xfc]);
        app.click(&app.by_id("restart"));
        app.wait_for(|app| film(app).video_width() == clip::WIDTH);
        assert_eq!(film(&app).current_time(), 0.0);
        // The first frame has a dark sky.
        let at = (10 * clip::WIDTH as usize + 160) * 4;
        let expected = &clip::frame(0)[at..at + 3];
        let sky = color(&app, 160.5, 10.5);
        for (ours, theirs) in sky.iter().zip(expected) {
            assert!(ours.abs_diff(*theirs) <= 2, "{sky:?}, not {expected:?}");
        }
    }

    #[test]
    fn the_film_plays_and_pauses() {
        let mut app = window();
        app.click(&app.by_id("play"));
        assert!(app.find_text("Pause").is_some());
        app.wait_for(|app| film(app).current_time() > 0.1);
        app.click(&app.by_id("play"));
        assert!(app.find_text("Play").is_some());
        // The clock shows the time of the frame on the page.
        let shown = format!("{:.1} s", film(&app).current_time());
        app.wait_for(|app| {
            let now = format!("{:.1} s", film(app).current_time());
            app.by_id("time").text_content().unwrap() == now
        });
        assert_ne!(shown, "0.0 s");
        app.click(&app.by_id("fit"));
        assert!(app.find_text("Fit: cover").is_some());
    }

    #[test]
    fn the_sun_crosses_the_sky() {
        let (first, middle, last) = (
            clip::sun(0),
            clip::sun(clip::LENGTH / 2),
            clip::sun(clip::LENGTH - 1),
        );
        assert!(first.0 < middle.0 && middle.0 < last.0);
        assert!(middle.1 < first.1 && middle.1 < last.1);
        let bytes = (clip::WIDTH * clip::HEIGHT * 4) as usize;
        assert_eq!(clip::frame(7).len(), bytes);
    }
}
