//! The lines of the log, the filter, and the view of a row. The log is
//! append-only, so the searchable text is made once per line.
use super::*;

pub(super) struct Line(pub(super) String, pub(super) usize, pub(super) String);

pub(super) fn line(text: &str) -> Line {
    let upper = text.to_uppercase();
    let mut words = upper.split(|letter: char| !letter.is_alphanumeric());
    let level = |word: &str| LEVELS.iter().position(|name| word.starts_with(name));
    Line(
        text.to_owned(),
        words.find_map(level).unwrap_or(1),
        text.to_lowercase(),
    )
}

impl Log {
    /// The places from `start` on of the lines that pass the filter.
    pub(super) fn passing(&self, start: usize) -> Vec<usize> {
        let words = self.words.get_untracked().to_lowercase();
        let least = self.level.get_untracked();
        let passes = |Line(_, level, text): &Line| *level >= least && text.contains(&words);
        self.lines.with_untracked(|lines| {
            let places = start..lines.len();
            places.filter(|place| passes(&lines[*place])).collect()
        })
    }
}

/// The line at `place`. A line never changes, so nothing here is reactive;
/// `VirtualFor` adds which of how many rows it is.
pub(super) fn row(log: Log, place: usize) -> ViewNode {
    let (level, text) = log.lines.with_untracked(|lines| {
        let Line(text, level, _) = &lines[place];
        (LEVELS[*level], text.clone())
    });
    view! {
        <div class={format!("row {level}")} role="listitem">
            <span class="number">{place + 1}</span>
            <span class="text">{text.clone()}</span>
        </div>
    }
}

#[test]
fn a_filter_in_follow_mode_shows_the_last_lines_that_pass() {
    let (mut app, log, _) = tests::open_made_up();
    let last = |app: &div::testing::TestApp| {
        let rows = app.document().elements_with_class("row").unwrap();
        let last = rows.last().unwrap();
        let place = last.get_attribute("aria-posinset").unwrap();
        (last.text_content().unwrap(), place.unwrap())
    };
    let printer = "100000ERROR job 99999: could not reach the printer";
    assert_eq!(last(&app), (printer.into(), "100000".into()));
    app.click(&app.by_role("searchbox", "Filter lines"));
    app.type_text("w");
    tests::frame(&mut app);
    let (text, place) = last(&app);
    assert!(text.starts_with("99967WARN"), "{text}");
    assert_eq!(place, "2000");
    assert!(log.follow.get_untracked());
}

#[test]
fn a_filter_that_leaves_nothing_does_not_start_follow_mode() {
    let (mut app, log, _) = tests::open_made_up();
    log.follow.set(false);
    app.click(&app.by_role("searchbox", "Filter lines"));
    let top = |app: &div::testing::TestApp| {
        let row = &app.document().elements_with_class("row").unwrap()[0];
        row.text_content().unwrap()
    };
    app.type_text("q");
    tests::frame(&mut app);
    assert!(top(&app).starts_with("1DEBUG"), "{}", top(&app));
    app.type_text("q");
    tests::frame(&mut app);
    assert_eq!(log.shown.with_untracked(Vec::len), 0);
    app.press(Key::Backspace);
    app.press(Key::Backspace);
    tests::frame(&mut app);
    assert!(top(&app).starts_with("1DEBUG"), "{}", top(&app));
    assert!(!log.follow.get_untracked());
}
