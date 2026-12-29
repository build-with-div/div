//! The log is append-only. Store the searchable text once per line and
//! keep each visible position alive while its contents change.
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

/// While following, count from the last line so that even a large change
/// in the number of matching lines keeps the same rows in the same places.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub(super) enum Position {
    FromTop(usize),
    FromBottom(usize),
}

/// The two spacers take up the height of the lines outside this window.
#[derive(Clone, Copy, PartialEq)]
pub(super) struct Window {
    pub(super) above: usize,
    pub(super) below: usize,
    count: usize,
    follow: bool,
}

impl Window {
    pub(super) fn positions(self) -> Vec<Position> {
        if self.follow {
            (0..self.count).rev().map(Position::FromBottom).collect()
        } else {
            (self.above..self.above + self.count)
                .map(Position::FromTop)
                .collect()
        }
    }
}

impl Log {
    pub(super) fn window(&self) -> Window {
        let rows = self.shown.with(Vec::len);
        let count = (self.height.get() / ROW).ceil() as usize;
        let follow = self.follow.get();
        let (above, end) = if follow {
            (rows.saturating_sub(count + SPARE), rows)
        } else {
            let first = (self.top.get() / ROW) as usize;
            (
                first.saturating_sub(SPARE).min(rows),
                (first + count + 1 + SPARE).min(rows),
            )
        };
        Window {
            above,
            below: rows - end,
            count: end - above,
            follow,
        }
    }
}

pub(super) fn row(log: Log, position: Position) -> ViewNode {
    // A row leaving the window can still be subscribed during a filter.
    let entry = create_memo(move || {
        log.shown.with(|shown| {
            let row = match position {
                Position::FromTop(offset) => offset,
                Position::FromBottom(offset) => shown.len().checked_sub(offset + 1)?,
            };
            Some((row, *shown.get(row)?))
        })
    });
    let place = move || entry.get().map(|(_, at)| at);
    let level = move || {
        place().map_or("", |at| {
            log.lines.with_untracked(|lines| LEVELS[lines[at].1])
        })
    };
    let text = move || {
        place().map_or_else(String::new, |at| {
            log.lines.with_untracked(|lines| lines[at].0.clone())
        })
    };
    view! {
        <div class={format!("row {}", level())}
            role="listitem" aria-posinset={entry.get().map_or(1, |(row, _)| row + 1)} aria-setsize={log.shown.with(Vec::len)}>
            <span class="number">{place().map(|at| at + 1).unwrap_or_default()}</span>
            <span class="text">{text()}</span>
        </div>
    }
}

#[test]
fn following_keeps_the_last_row_and_updates_its_position() {
    let (mut app, log, _) = tests::open_made_up();
    let last = |app: &div::testing::TestApp| {
        app.document()
            .elements_with_class("row")
            .unwrap()
            .pop()
            .unwrap()
    };
    let before = last(&app);
    assert_eq!(
        before.get_attribute("aria-posinset").unwrap().as_deref(),
        Some("100000")
    );
    app.click(&app.by_role("searchbox", "Filter lines"));
    app.type_text("w");
    tests::frame(&mut app);
    let after = last(&app);
    assert!(before.is_same_node(&after).unwrap());
    assert!(after.text_content().unwrap().starts_with("99967WARN"));
    assert_eq!(
        after.get_attribute("aria-posinset").unwrap().as_deref(),
        Some("2000")
    );
    assert!(log.follow.get_untracked());
}

#[test]
fn filtering_reuses_the_visible_position_and_changes_its_line() {
    let (mut app, log, _) = tests::open_made_up();
    log.follow.set(false);
    log.scroll(0.);
    tests::frame(&mut app);
    let first = || app.document().elements_with_class("row").unwrap()[0].clone();
    let before = first();
    log.words.set("pRiNtEr".to_string());
    log.filter();
    tests::frame(&mut app);
    let after = app.document().elements_with_class("row").unwrap()[0].clone();
    assert!(before.is_same_node(&after).unwrap());
    assert!(after.text_content().unwrap().starts_with("100ERROR"));
    assert_eq!(
        after.get_attribute("class").unwrap().as_deref(),
        Some("row ERROR")
    );
}
