//! Log viewer: 100,000 lines, a filter, and a follow mode that keeps the newest
//! line in sight. It reads the file given as the argument and what is added to
//! it later, or makes a log up. Only the rows in sight have elements: all are
//! `ROW` pixels high, so the place of each one is known without layout.

// A release build with a window opens no console on Windows.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

#[cfg(test)]
mod tests;

use std::io::{Read, Seek, SeekFrom};
use std::path::PathBuf;
use std::rc::Rc;
use std::time::Duration;

use div::prelude::*;
use div::task::{spawn_blocking, spawn_local, time};
use div_components::primitives::{SelectOptions, SelectState, SwitchOptions, SwitchState};
use div_components::*;

/// The height of a row, also in log.css.
const ROW: f64 = 20.0;
/// Rows above and below the ones in sight, ready for the next scroll.
const SPARE: usize = 10;
/// How often the source is asked for new lines.
const PERIOD: Duration = Duration::from_millis(250);

stylesheet!(sheet, "src/log.css");

const LEVELS: [&str; 4] = ["DEBUG", "INFO", "WARN", "ERROR"];

/// A line's text and level: the first one of `LEVELS` it names, or `INFO`.
struct Line(String, usize);

fn line(text: &str) -> Line {
    let upper = text.to_uppercase();
    let mut words = upper.split(|letter: char| !letter.is_alphanumeric());
    let level = |word: &str| LEVELS.iter().position(|name| word.starts_with(name));
    Line(text.to_owned(), words.find_map(level).unwrap_or(1))
}

enum Source {
    /// A file, how much of it is read, and the start of its unfinished line.
    File(PathBuf, u64, Vec<u8>),
    /// A made-up log, and how many lines it has.
    MadeUp(usize),
}

impl Source {
    /// The lines since the last call.
    fn read(&mut self) -> std::io::Result<Vec<Line>> {
        match self {
            Self::File(path, done, rest) => {
                let mut file = std::fs::File::open(path)?;
                if file.metadata()?.len() < *done {
                    (*done, *rest) = (0, Vec::new()); // It was started again.
                }
                file.seek(SeekFrom::Start(*done))?;
                *done += file.read_to_end(rest)? as u64;
                let end = rest.iter().rposition(|byte| *byte == b'\n');
                let whole: Vec<u8> = rest.drain(..end.map_or(0, |end| end + 1)).collect();
                let text = String::from_utf8_lossy(&whole);
                Ok(text.lines().map(line).collect())
            }
            Self::MadeUp(count) => {
                let start = *count;
                *count += if start == 0 { 100_000 } else { 3 };
                let text = |job| match job % 100 {
                    99 => format!("ERROR job {job}: could not reach the printer"),
                    33 | 66 => format!("WARN  job {job}: the queue is long"),
                    rest if rest % 4 == 0 => format!("DEBUG job {job}: looked at the queue"),
                    _ => format!("INFO  job {job}: printed a page"),
                };
                Ok((start..*count).map(|job| line(&text(job))).collect())
            }
        }
    }
}

/// The app's state. Signals are `Copy`, so every handler can have it.
#[derive(Clone, Copy)]
struct Log {
    lines: Signal<Vec<Line>>,
    /// The places in `lines` of the ones that pass the filter.
    shown: Signal<Vec<usize>>,
    words: Signal<String>,
    level: Signal<usize>,
    follow: Signal<bool>,
    /// Why the source cannot be read, or nothing.
    problem: Signal<Option<String>>,
    /// The box that scrolls, how far down it is, and its height.
    port: NodeRef,
    top: Signal<f64>,
    height: Signal<f64>,
}

impl Log {
    fn new() -> Self {
        Self {
            lines: create_signal(Vec::new()),
            shown: create_signal(Vec::new()),
            words: create_signal(String::new()),
            level: create_signal(0),
            follow: create_signal(true),
            problem: create_signal(None),
            port: create_node_ref(),
            top: create_signal(0.0),
            height: create_signal(0.0),
        }
    }

    /// The places from `start` on of the lines that pass the filter.
    fn passing(&self, start: usize) -> Vec<usize> {
        let words = self.words.get_untracked().to_lowercase();
        let least = self.level.get_untracked();
        let passes =
            |Line(text, level): &Line| *level >= least && text.to_lowercase().contains(&words);
        self.lines.with_untracked(|lines| {
            let places = start..lines.len();
            places.filter(|place| passes(&lines[*place])).collect()
        })
    }

    /// Add lines at the end. The ones before them are not filtered again.
    fn append(&self, new: Vec<Line>) {
        let start = self.lines.with_untracked(Vec::len);
        self.lines.update(|lines| lines.extend(new));
        let new = self.passing(start);
        self.shown.update(|shown| shown.extend(new));
        self.keep_up();
    }

    /// Filter every line again.
    fn filter(&self) {
        self.shown.set(self.passing(0));
        if !self.follow.get_untracked() {
            self.scroll(0.0);
        }
        self.keep_up();
    }

    /// In follow mode, scroll to the last row.
    fn keep_up(&self) {
        if self.follow.get_untracked() {
            self.scroll(self.shown.with_untracked(Vec::len) as f64 * ROW);
        }
    }

    fn scroll(&self, top: f64) {
        let Some(port) = self.port.get() else { return };
        // To the side, it stays where the user has scrolled it.
        let left = port.scroll_left().expect("the log scrolls");
        port.scroll_to(left, top).expect("the log scrolls");
        self.top.set(port.scroll_top().expect("the log scrolls"));
    }

    /// The box was scrolled. If the user did it, leaving the end ends follow
    /// mode and coming back to it starts it again.
    fn scrolled(&self) {
        let Some(port) = self.port.get() else { return };
        let top = port.scroll_top().expect("the log scrolls");
        if top != self.top.get_untracked() {
            self.top.set(top);
            let end = self.shown.with_untracked(Vec::len) as f64 * ROW;
            let bottom = top + self.height.get_untracked();
            // At the end, the two can be part of a pixel apart.
            self.follow.set(bottom >= end - 1.0);
        }
    }

    /// The rows to build: the ones in sight and `SPARE` more on both sides.
    fn window(&self) -> std::ops::Range<usize> {
        let first = (self.top.get() / ROW) as usize;
        let count = (self.height.get() / ROW).ceil() as usize + 1;
        let rows = self.shown.with(Vec::len);
        first.saturating_sub(SPARE).min(rows)..(first + count + SPARE).min(rows)
    }
}

/// Ask the source for new lines, on another thread, until the window closes.
fn watch(log: Log, mut source: Source) {
    spawn_local(async move {
        loop {
            let new;
            (new, source) = spawn_blocking(move || (source.read(), source)).await;
            let problem = new.as_ref().err().map(ToString::to_string);
            let new = new.unwrap_or_default();
            // Without news there is nothing to draw again.
            if !new.is_empty() || problem != log.problem.get_untracked() {
                log.problem.set(problem);
                log.append(new);
            }
            time::sleep(PERIOD).await;
        }
    })
    .detach();
}

fn row(log: Log, row: usize, place: usize) -> ViewNode {
    let line = |lines: &Vec<Line>| (lines[place].0.clone(), LEVELS[lines[place].1]);
    let (text, level) = log.lines.with_untracked(line);
    view! {
        <div class={format!("row {level}")} style:top={format!("{}px", row as f64 * ROW)}
            role="listitem" aria-posinset={row + 1} aria-setsize={log.shown.with(Vec::len)}>
            <span class="number">{place + 1}</span>
            <span class="text">{text}</span>
        </div>
    }
}

/// The filter's fields and the switch of follow mode.
fn controls(log: Log) -> ViewNode {
    let level = SelectState::new(SelectOptions {
        default_value: Some("0".to_owned()),
        on_value_change: Some(Rc::new(move |level: Option<String>| {
            let level = level.and_then(|level| level.parse().ok());
            log.level.set(level.unwrap_or(0));
            log.filter();
        })),
        ..Default::default()
    });
    let follow = SwitchState::new(SwitchOptions {
        checked: Some(log.follow),
        on_checked_change: Some(Rc::new(move |follow| {
            log.follow.set(follow);
            log.keep_up();
        })),
        ..Default::default()
    });
    let typed = move |event: &Event| {
        let words = event.target().and_then(|field| field.control_value().ok()?);
        log.words.set(words.unwrap_or_default());
        log.filter();
    };
    view! {
        <div class="controls">
            <Input input_type={"search"} placeholder={"Filter lines"} on:input={typed}
                ref={|field: &Element| field.set_attribute("aria-label", "Filter lines").unwrap()} />
            <Label html_for={"level"}>"At least"</Label>
            <Select state={level}>
                <SelectTrigger width={"110px"} id={"level"}><SelectValue /></SelectTrigger>
                <SelectContent>
                    {LEVELS.iter().enumerate().map(|(level, name)| view! {
                        <SelectItem value={level.to_string()}>{*name}</SelectItem>
                    }).collect::<Vec<_>>()}
                </SelectContent>
            </Select>
            <Switch state={follow} id={"follow"} />
            <Label html_for={"follow"}>"Follow"</Label>
        </div>
    }
}

fn app(log: Log) -> ViewNode {
    let document = current_document();
    register_fonts(&document).expect("the bundled fonts are valid");
    document.adopt_stylesheet(&sheet::SHEET).expect("valid CSS");
    let sizes = ResizeObserver::new(&document, move |entries, _| {
        log.height.set(entries[0].content_box_size.block_size);
        log.keep_up();
    });
    // A memo, so a scroll by a few pixels does not look at the rows again.
    let window = create_memo(move || log.window());
    let rows = move || {
        let place = |at| log.shown.with(|shown| Some((at, *shown.get(at)?)));
        window.get().filter_map(place).collect::<Vec<_>>()
    };
    let view = view! {
        <main class="app">
            {controls(log)}
            <div class="port" role="list" aria-label="Log" tabindex="0" ref={log.port}
                on:scroll={move |_| log.scrolled()}>
                <div class="all" style:height={format!("{}px", log.shown.with(Vec::len) as f64 * ROW)}>
                    {For(rows, |at| *at, move |(at, place)| row(log, at, place))}
                </div>
            </div>
            <p class="count">{format!("{} of {} lines", log.shown.with(Vec::len), log.lines.with(Vec::len))}</p>
            <p class="problem" role="alert">{log.problem.get().unwrap_or_default()}</p>
        </main>
    };
    let port = log.port.get().expect("the view has made it");
    sizes.observe(&port, ResizeObserverBox::ContentBox);
    on_cleanup(move || sizes.disconnect());
    view
}

fn main() -> Result<(), Error> {
    let file = std::env::args_os().nth(1);
    let file = file.map(|file| Source::File(file.into(), 0, Vec::new()));
    App::new("dev.example.log-viewer")
        .name("Log viewer")
        .style_preset(PRESET)
        .window(WindowSpec::new("main").size(960.0, 640.0), move || {
            let log = Log::new();
            watch(log, file.unwrap_or(Source::MadeUp(0)));
            app(log)
        })
        .run()
}
