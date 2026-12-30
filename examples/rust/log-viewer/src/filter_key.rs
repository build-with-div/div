//! Time a key through the search field, including the frame that shows it.
use super::{frame, open_made_up, Instant, Key};

fn pictures(prefix: &str) {
    let (mut app, log, _) = open_made_up();
    let shot = |app: &div::testing::TestApp, name: &str| {
        std::fs::write(format!("{prefix}-{name}.png"), app.render_png()).unwrap();
    };
    shot(&app, "end");
    app.click(&app.by_role("searchbox", "Filter lines"));
    app.type_text("w");
    frame(&mut app);
    shot(&app, "warn");
    app.press(Key::Backspace);
    frame(&mut app);
    log.append(vec![super::line(&format!("ERROR {}", "long ".repeat(400)))]);
    frame(&mut app);
    shot(&app, "wide");
    let port = log.list.port.get().unwrap();
    port.scroll_by(300.0, 0.0).unwrap();
    frame(&mut app);
    shot(&app, "right");
    port.scroll_to(0., 25007.).unwrap();
    frame(&mut app);
    shot(&app, "middle");
    port.scroll_to(0., 0.).unwrap();
    frame(&mut app);
    shot(&app, "start");
}

pub(super) fn measure() {
    if let Ok(prefix) = std::env::var("DIV_ROW_PICTURES") {
        pictures(&prefix);
    }
    for follow in [false, true] {
        let (mut app, log, _) = open_made_up();
        app.click(&app.by_role("searchbox", "Filter lines"));
        app.document().set_phase_timing(true).unwrap();
        log.follow.set(follow);
        log.filter();
        frame(&mut app);
        let mut typed = Vec::new();
        let mut erased = Vec::new();
        let mut phases = Vec::new();
        for _ in 0..21 {
            // Only WARN lines contain a W in the generated log.
            app.document().take_phase_times().unwrap();
            let start = Instant::now();
            app.type_text("w");
            app.advance_frames(1, 16.0);
            typed.push(start.elapsed());
            phases.push(app.document().take_phase_times().unwrap());
            assert_eq!(log.shown.with_untracked(Vec::len), 2_000);
            frame(&mut app);
            assert_eq!(log.follow.get_untracked(), follow);

            let start = Instant::now();
            app.press(Key::Backspace);
            app.advance_frames(1, 16.0);
            erased.push(start.elapsed());
            assert_eq!(log.shown.with_untracked(Vec::len), 100_000);
            frame(&mut app);
            assert_eq!(log.follow.get_untracked(), follow);
        }
        println!(
            "first w {:.2?} (style {:.2?}, layout {:.2?}, record {:.2?}), first Backspace {:.2?}",
            typed[0], phases[0].style, phases[0].layout, phases[0].paint_recording, erased[0]
        );
        typed.sort();
        erased.sort();
        let mut median = |time: fn(&div::PhaseTimes) -> std::time::Duration| {
            phases.sort_by_key(time);
            time(&phases[10])
        };
        println!(
            "search field, follow {follow}: w {:.2?} (style {:.2?}, layout {:.2?}, record {:.2?}), Backspace {:.2?}",
            typed[10],
            median(|p| p.style),
            median(|p| p.layout),
            median(|p| p.paint_recording),
            erased[10]
        );
    }
}
