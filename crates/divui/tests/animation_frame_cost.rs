//! Animation callbacks after the first window frame. Count every frame
//! handed to the presenter, excluding time in the display driver.
#![cfg(any(
    all(feature = "linux", target_os = "linux"),
    all(feature = "macos", target_os = "macos"),
    all(feature = "windows", target_os = "windows")
))]

use div::{App, Document, Element, WindowOptions};
use div_platform::{PlatformApplication, PlatformEvent, SoftwareFrame};
use std::cell::Cell;
use std::rc::Rc;
use std::time::Instant;

fn page() -> (App, Document, Element) {
    let doc = Document::new(1000, 800).unwrap();
    let label = Element::create(&doc, "div").unwrap();
    label
        .set_attribute("style", "padding: 20px; background: navy; color: white")
        .unwrap();
    label.set_text("Ready").unwrap();
    doc.body().append_child(&label).unwrap();
    let app = App::from_document(doc.clone(), WindowOptions::default()).unwrap();
    (app, doc, label)
}

fn tick(app: &mut App, time: f64) -> Option<SoftwareFrame> {
    assert!(app.has_frame_callbacks());
    app.render_frame(time, true).unwrap()
}

fn presented(app: &mut App, frame_number: u64, time_ms: f64) {
    app.event(PlatformEvent::Presented {
        frame_number,
        time_ms,
    })
    .unwrap();
}

#[test]
#[ignore = "release timing of the window path up to presentation"]
fn empty_callback_cost() {
    let (mut app, doc, _) = page();
    drop(app.render(0.0).unwrap());
    presented(&mut app, 1, 0.0);
    let calls = Rc::new(Cell::new(0));
    let mut frames = 0;
    let mut samples = [0.0; 5];
    let count = 500;
    for sample in &mut samples {
        let start = Instant::now();
        for _ in 0..count {
            let seen = calls.clone();
            doc.request_animation_frame(move |_| seen.set(seen.get() + 1));
            let time = f64::from(calls.get() + 1) * 16.0;
            assert!(app.is_animating());
            if let Some(frame) = tick(&mut app, time) {
                std::hint::black_box(&frame);
                frames += 1;
                presented(&mut app, frames + 1, time);
            }
        }
        *sample = start.elapsed().as_secs_f64() * 1e6 / f64::from(count);
    }
    samples.sort_by(f64::total_cmp);
    assert_eq!(calls.get(), count * samples.len() as i32);
    assert_eq!(frames, 0);
    println!(
        "callbacks {} frames {frames} median {:.3} us batches {samples:.3?}",
        calls.get(),
        samples[2]
    );
}

#[test]
fn callback_pictures() {
    let (mut app, doc, label) = page();
    let (mut reference, _, control) = page();
    let _ = reference.render(0.0).unwrap();
    presented(&mut reference, 1, 0.0);
    let mut shown = app.render(0.0).unwrap();
    let mut frames = 1;
    presented(&mut app, frames, 0.0);
    for i in 1..=8 {
        let time = f64::from(i) * 16.0;
        let label = label.clone();
        doc.request_animation_frame(move |_| match i {
            2 => label.set_text("Working").unwrap(),
            4 => label
                .set_attribute("style", "padding: 40px; background: yellow")
                .unwrap(),
            6 => label.set_text("Done").unwrap(),
            _ => {}
        });
        let result = tick(&mut app, time);
        assert_eq!(result.is_some(), matches!(i, 2 | 4 | 6));
        if let Some(frame) = result {
            frames += 1;
            presented(&mut app, frames, time);
            shown = frame;
        }
        match i {
            2 => control.set_text("Working").unwrap(),
            4 => control
                .set_attribute("style", "padding: 40px; background: yellow")
                .unwrap(),
            6 => control.set_text("Done").unwrap(),
            _ => {}
        }
        let forced = reference.render(time).unwrap();
        assert!(shown.pixels == forced.pixels, "callback {i}");
        presented(&mut reference, i as u64 + 1, time);
        if let Some(path) = std::env::var_os("DIV_FRAME_DUMP") {
            let path = std::path::PathBuf::from(path);
            std::fs::create_dir_all(&path).unwrap();
            std::fs::write(path.join(format!("callback-{i}.rgba")), &*shown.pixels).unwrap();
        }
    }
}

#[test]
fn first_frame_resize_and_accessibility_changes_still_reach_the_window() {
    let (mut app, doc, label) = page();
    doc.request_animation_frame(|_| {});
    assert!(tick(&mut app, 0.0).is_some());
    presented(&mut app, 1, 0.0);
    app.accessibility_requested().unwrap();
    app.accessibility_update().unwrap();
    doc.request_animation_frame(move |_| label.set_accessibility_label("new").unwrap());
    assert!(tick(&mut app, 16.0).is_some());
    assert!(app.accessibility_changed());
    assert!(app
        .accessibility_update()
        .unwrap()
        .nodes
        .iter()
        .any(|(_, n)| n.label() == Some("new")));
    presented(&mut app, 2, 16.0);
    doc.request_animation_frame(|_| {});
    assert!(tick(&mut app, 32.0).is_none());
    app.event(PlatformEvent::Resized(
        div::ViewportMetrics::from_physical_size(500, 300, 1.0).unwrap(),
    ))
    .unwrap();
    doc.request_animation_frame(|_| {});
    let resized = app.render(48.0).unwrap();
    assert_eq!((resized.width, resized.height), (500, 300));
    assert_eq!(resized.damage, None);
}

#[test]
fn a_callback_can_queue_another_without_a_present() {
    let (mut app, doc, label) = page();
    let original = app.render(0.0).unwrap();
    presented(&mut app, 1, 0.0);
    let next = doc.clone();
    doc.request_animation_frame(move |_| {
        next.request_animation_frame(move |_| label.set_text("changed").unwrap());
    });
    assert!(tick(&mut app, 16.0).is_none());
    let changed = tick(&mut app, 32.0).unwrap();
    assert!(original.pixels != changed.pixels);
    presented(&mut app, 2, 32.0);
    assert!(!app.has_frame_callbacks());
    doc.request_animation_frame(|_| {});
    let exposure = app.render(48.0).unwrap();
    assert!(exposure.pixels == changed.pixels);
    assert!(!app.has_frame_callbacks());
}
