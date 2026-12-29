//! The viewer through its own controls, with a made-up log and with a file.

use std::sync::atomic::{AtomicU32, Ordering};

use div::testing::TestApp;

use super::*;
#[path = "accessibility_tests.rs"]
mod accessibility;

/// The viewer with nothing in it, and its state.
fn open() -> (TestApp, Log) {
    let log = Log::new();
    let app = TestApp::new(LogicalSize::new(960.0, 640.0))
        .style_preset(PRESET)
        .mount(move || app(log));
    (app, log)
}

/// The viewer with 100,000 lines, and the log they come from.
pub(crate) fn open_made_up() -> (TestApp, Log, Source) {
    let (mut app, log) = open();
    let mut source = Source::MadeUp(0);
    log.append(source.read().unwrap());
    frame(&mut app);
    (app, log, source)
}

/// One frame for the scroll and one for what it changes.
pub(crate) fn frame(app: &mut TestApp) {
    app.advance_frames(2, 16.0);
}

fn port(app: &TestApp) -> Element {
    app.by_role("list", "Log")
}

/// The numbers and texts of the rows inside the box, from top to bottom.
/// Panics if two rows are not one row's height apart.
fn in_sight(app: &TestApp) -> Vec<String> {
    let port = port(app).bounding_rect().unwrap().unwrap();
    let mut rows: Vec<(f32, String)> = app
        .document()
        .elements_with_class("row")
        .unwrap()
        .iter()
        .map(|row| {
            let rect = row.bounding_rect().unwrap().unwrap();
            (rect.y, row.text_content().unwrap())
        })
        .filter(|(y, _)| *y + ROW as f32 > port.y && *y < port.y + port.height)
        .collect();
    rows.sort_by(|a, b| a.0.total_cmp(&b.0));
    for pair in rows.windows(2) {
        assert_eq!(pair[1].0 - pair[0].0, ROW as f32, "{pair:?}");
    }
    rows.into_iter().map(|(_, text)| text).collect()
}

fn count(app: &TestApp) -> String {
    let count = &app.document().elements_with_class("count").unwrap()[0];
    count.text_content().unwrap()
}

fn follows(app: &TestApp) -> bool {
    let follow = app.by_role("switch", "Follow");
    follow.get_attribute("aria-checked").unwrap().as_deref() == Some("true")
}

fn wheel(app: &mut TestApp, down: f64) {
    let at = app.center_of(&port(app));
    app.wheel(at, Point { x: 0.0, y: down });
    frame(app);
}

#[test]
fn only_the_rows_in_sight_have_elements() {
    let (mut app, _, _) = open_made_up();
    assert_eq!(count(&app), "100000 of 100000 lines");
    let elements = |app: &TestApp| app.document().elements_with_class("row").unwrap().len();
    assert!((30..60).contains(&elements(&app)), "{}", elements(&app));
    let rows = in_sight(&app);
    let last = "100000ERROR job 99999: could not reach the printer";
    assert_eq!(rows.last().map(String::as_str), Some(last));

    // Any place is reached at once, and every row there is the right one.
    let height = port(&app).client_height().unwrap() as usize;
    for first in [50_000, 7, 99_000, 0] {
        let top = first as f64 * ROW;
        port(&app).scroll_to(0.0, top).unwrap();
        frame(&mut app);
        let rows = in_sight(&app);
        assert_eq!(rows.len(), height.div_ceil(ROW as usize));
        for (index, row) in rows.iter().enumerate() {
            let job = first + index;
            assert!(row.starts_with(&format!("{}", job + 1)), "{row}");
            assert!(row.contains(&format!("job {job}:")), "{row}");
        }
        assert!((30..60).contains(&elements(&app)), "{}", elements(&app));
    }

    // A smaller window shows fewer rows, and a larger one more.
    app.resize(LogicalSize::new(960.0, 300.0));
    frame(&mut app);
    let few = in_sight(&app).len();
    app.resize(LogicalSize::new(960.0, 900.0));
    frame(&mut app);
    assert!(in_sight(&app).len() > few + 20);
    assert!(app.take_reported_errors().is_empty());
}

#[test]
fn follow_mode_stays_at_the_end_until_the_user_leaves_it() {
    let (mut app, log, mut source) = open_made_up();
    let last = |app: &TestApp| in_sight(app).pop().unwrap();
    assert!(follows(&app));
    log.append(source.read().unwrap());
    frame(&mut app);
    assert!(last(&app).starts_with("100003"));
    assert!(follows(&app));

    // A little is enough to leave it: less than a row.
    wheel(&mut app, -8.0);
    assert!(!follows(&app));
    wheel(&mut app, 8.0);
    assert!(follows(&app));

    // Away from the end, new lines move nothing.
    wheel(&mut app, -400.0);
    assert!(!follows(&app));
    let before = in_sight(&app);
    assert!(!before.last().unwrap().starts_with("10000"));
    log.append(source.read().unwrap());
    frame(&mut app);
    assert_eq!(in_sight(&app), before);
    assert_eq!(count(&app), "100006 of 100006 lines");

    // Back at the end, it goes on; so it does with the switch.
    wheel(&mut app, 5000.0);
    assert!(follows(&app));
    app.click(&app.by_role("switch", "Follow"));
    log.append(source.read().unwrap());
    frame(&mut app);
    assert!(!follows(&app));
    assert!(last(&app).starts_with("100006"));
    app.click(&app.by_role("switch", "Follow"));
    frame(&mut app);
    assert!(follows(&app));
    assert!(last(&app).starts_with("100009"));

    // A window of another height keeps the end in sight.
    app.resize(LogicalSize::new(960.0, 400.0));
    frame(&mut app);
    assert!(last(&app).starts_with("100009"));
    assert!(follows(&app));
}

#[test]
fn the_filter_takes_words_and_a_level() {
    let (mut app, log, mut source) = open_made_up();
    app.click(&app.by_role("searchbox", "Filter lines"));
    app.type_text("PRINTER");
    frame(&mut app);
    assert_eq!(count(&app), "1000 of 100000 lines");
    let rows = in_sight(&app);
    assert_eq!(
        rows.last().unwrap(),
        "100000ERROR job 99999: could not reach the printer"
    );
    assert!(rows.iter().all(|row| row.contains("the printer")));

    // Only the new lines that pass are added.
    for _ in 0..34 {
        log.append(source.read().unwrap());
    }
    frame(&mut app);
    assert_eq!(count(&app), "1001 of 100102 lines");
    assert!(in_sight(&app).last().unwrap().starts_with("100100ERROR"));

    app.type_text(" on fire");
    frame(&mut app);
    assert_eq!(count(&app), "0 of 100102 lines");
    assert!(in_sight(&app).is_empty());

    let field = app.by_role("searchbox", "Filter lines");
    field.edit_text(EditCommand::SelectAll).unwrap();
    app.press(Key::Delete);
    assert_eq!(count(&app), "100102 of 100102 lines");
    app.click(&app.by_role("combobox", "At least"));
    app.advance_frames(20, 16.0);
    app.click(&app.by_role("option", "WARN"));
    app.advance_frames(20, 16.0);
    // Three of every hundred, and none in the two after the last hundred.
    assert_eq!(count(&app), "3003 of 100102 lines");
    let rows = in_sight(&app);
    assert!(rows
        .iter()
        .all(|row| row.contains("WARN") || row.contains("ERROR")));
}

#[test]
fn the_keys_scroll_it_and_a_long_line_stays_in_view() {
    let (mut app, log, mut source) = open_made_up();
    port(&app).focus().unwrap();
    app.press(Key::Home);
    app.advance_frames(60, 16.0);
    assert!(in_sight(&app)[0].starts_with("1DEBUG job 0:"));
    assert!(!follows(&app));
    app.press(Key::End);
    app.advance_frames(60, 16.0);
    assert!(in_sight(&app).last().unwrap().starts_with("100000"));
    assert!(follows(&app));

    // New lines move the log down, and leave it where it is to the side.
    log.append(vec![line(&"long ".repeat(400))]);
    frame(&mut app);
    port(&app).scroll_by(300.0, 0.0).unwrap();
    log.append(source.read().unwrap());
    frame(&mut app);
    assert!(in_sight(&app).last().unwrap().starts_with("100004"));
    assert_eq!(port(&app).scroll_left().unwrap(), 300.0);
    assert!(app.take_reported_errors().is_empty());
}

/// A log file for one test, deleted when it ends.
struct LogFile(PathBuf);

impl LogFile {
    fn new() -> Self {
        static NEXT: AtomicU32 = AtomicU32::new(0);
        let number = NEXT.fetch_add(1, Ordering::Relaxed);
        let name = format!("div-example-log-{}-{number}.log", std::process::id());
        Self(std::env::temp_dir().join(name))
    }

    fn add(&self, text: &[u8]) {
        let mut file = std::fs::OpenOptions::new();
        let mut file = file.append(true).create(true).open(&self.0).unwrap();
        std::io::Write::write_all(&mut file, text).unwrap();
    }
}

impl Drop for LogFile {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}

#[test]
fn a_file_is_read_as_it_grows() {
    let file = LogFile::new();
    let mut source = Source::File(file.0.clone(), 0, Vec::new());
    let mut read = || {
        let lines = source.read().unwrap();
        let line = |Line(text, level, _)| format!("{} {text}", LEVELS[level]);
        lines.into_iter().map(line).collect::<Vec<_>>()
    };
    file.add(b"12:00 [Warning] low disk\r\nstarted\n12:01 err");
    assert_eq!(read(), ["WARN 12:00 [Warning] low disk", "INFO started"]);
    assert!(read().is_empty());
    file.add("or: déjà vu\n".as_bytes());
    assert_eq!(read(), ["ERROR 12:01 error: déjà vu"]);
    file.add(b"debug \xff\n");
    assert_eq!(read(), ["DEBUG debug \u{fffd}"]);
    // The program that writes it starts it again.
    std::fs::write(&file.0, "info: hello\n").unwrap();
    assert_eq!(read(), ["INFO info: hello"]);
}

#[test]
fn the_window_shows_what_is_written_to_the_file() {
    let file = LogFile::new();
    let (mut app, log) = open();
    // After the mount, which waits for the tasks the view starts to end.
    watch(log, Source::File(file.0.clone(), 0, Vec::new()));
    let problem = |app: &TestApp| !app.all_by_role("alert").is_empty();
    app.wait_for(problem);
    file.add(b"info one\n");
    app.wait_for(|app| count(app) == "1 of 1 lines");
    assert!(!problem(&app));
    file.add(b"info two\n");
    app.wait_for(|app| count(app) == "2 of 2 lines");
    assert_eq!(in_sight(&app), ["1info one", "2info two"]);
}
