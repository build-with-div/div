//! What the viewer costs, run by hand in a release build:
//! `cargo test --release -p log-viewer -- --ignored --nocapture`.

use std::time::Instant;

use super::*;
use crate::tests::{frame, open_made_up};

#[path = "filter_key.rs"]
mod filter_key;

/// Times `step` and the frame after it, and prints the median.
fn measure(name: &str, app: &mut div::testing::TestApp, count: usize, step: impl Fn(usize)) {
    app.document().set_phase_timing(true).unwrap();
    let mut phases = Vec::new();
    let mut steps = Vec::new();
    let mut times: Vec<f64> = (0..count)
        .map(|at| {
            app.document().take_phase_times().unwrap();
            let start = Instant::now();
            step(at);
            steps.push(start.elapsed());
            app.advance_frames(1, 16.0);
            let time = start.elapsed().as_secs_f64() * 1e3;
            phases.push(app.document().take_phase_times().unwrap());
            frame(app);
            time
        })
        .collect();
    times.sort_by(f64::total_cmp);
    steps.sort();
    let mut median = |time: fn(&div::PhaseTimes) -> Duration| {
        phases.sort_by_key(time);
        time(&phases[count / 2]).as_secs_f64() * 1e3
    };
    println!(
        "{name:<40} {:>8.2} ms (step {:.2?}, style {:.2}, layout {:.2}, record {:.2})",
        times[count / 2],
        steps[count / 2],
        median(|p| p.style),
        median(|p| p.layout),
        median(|p| p.paint_recording)
    );
}

#[test]
#[ignore = "a record of cost, run by hand"]
fn record_what_a_key_and_a_scroll_cost() {
    let (mut app, log, mut source) = open_made_up();
    // Only filtering the lines, which is the app's own work.
    let start = Instant::now();
    for _ in 0..10 {
        std::hint::black_box(log.passing(0));
    }
    println!("filtering 100,000 lines: {:.2?}", start.elapsed() / 10);
    log.follow.set(false);
    log.list.scroll_to_row(0, RowAlign::Start);
    frame(&mut app);
    measure("a filter key, all rows change", &mut app, 20, |at| {
        log.words
            .set(if at % 2 == 0 { "WARN" } else { "INFO" }.to_owned());
        log.filter();
    });
    log.words.set(String::new());
    log.filter();
    frame(&mut app);
    for (name, rows) in [("a row", 1), ("ten rows", 10), ("a page", 50)] {
        let port = log.list.port.get().unwrap();
        measure(&format!("a scroll by {name}"), &mut app, 20, |at| {
            let top = 2000.0 + (at * rows) as f64 * ROW;
            port.scroll_to(0.0, top).unwrap();
        });
    }
    log.follow.set(true);
    log.list.scroll_to_end();
    frame(&mut app);
    measure("a frame without a change", &mut app, 20, |_| {});
    let source = std::cell::RefCell::new(&mut source);
    measure("three lines added in follow mode", &mut app, 20, |_| {
        log.append(source.borrow_mut().read().unwrap());
    });
    filter_key::measure();
}
