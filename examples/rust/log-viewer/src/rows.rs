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

pub(super) fn row(log: Log, row: usize) -> ViewNode {
    // A row leaving the window can still be subscribed during a filter.
    let place = create_memo(move || log.shown.with(|shown| shown.get(row).copied()));
    let level = move || {
        place.get().map_or("", |at| {
            log.lines.with_untracked(|lines| LEVELS[lines[at].1])
        })
    };
    let text = move || {
        place.get().map_or_else(String::new, |at| {
            log.lines.with_untracked(|lines| lines[at].0.clone())
        })
    };
    view! {
        <div class={format!("row {}", level())} style:top={format!("{}px", row as f64 * ROW)}
            role="listitem" aria-posinset={row + 1} aria-setsize="-1">
            <span class="number">{place.get().map(|at| at + 1).unwrap_or_default()}</span>
            <span class="text">{text()}</span>
        </div>
    }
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
