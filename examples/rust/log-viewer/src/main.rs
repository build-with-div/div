//! Log viewer: 100,000 lines, a filter, and a follow mode that keeps the newest
//! line in sight. It reads the file given as the argument and what is added to
//! it later, or makes a log up. `VirtualFor` gives elements only to the rows in
//! sight.

// A release build with a window opens no console on Windows.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

#[cfg(test)]
mod cost;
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
/// How often the source is asked for new lines.
const PERIOD: Duration = Duration::from_millis(250);

stylesheet!(sheet, "src/log.css");

const LEVELS: [&str; 4] = ["DEBUG", "INFO", "WARN", "ERROR"];

mod rows;
use rows::{line, row, Line};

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
    /// What scrolls, and which rows are in sight.
    list: VirtualList,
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
            list: create_virtual_list(VirtualListOptions {
                row_height: ROW,
                stay_at_end: true,
                ..Default::default()
            }),
        }
    }

    /// Add lines at the end. The ones before them are not filtered again.
    fn append(&self, new: Vec<Line>) {
        let start = self.lines.with_untracked(Vec::len);
        self.lines.update(|lines| lines.extend(new));
        let new = self.passing(start);
        self.shown.update(|shown| shown.extend(new));
    }

    /// Filter every line again, and show the first ones that pass, or in
    /// follow mode the last ones.
    fn filter(&self) {
        self.shown.set(self.passing(0));
        if !self.follow.get_untracked() {
            self.list.scroll_to_row(0, RowAlign::Start);
        }
    }

    /// Scrolling away from the end ends follow mode, and coming back to it
    /// starts it again. A few rows that all fit are not scrolled.
    fn follow_where_it_is(&self) {
        let at_end = self.list.is_at_end();
        let Some(port) = untrack(|| self.list.port.get()) else {
            return;
        };
        let metrics = port.scroll_metrics().ok().flatten();
        if metrics.is_some_and(|it| it.scroll_height > it.client_height) {
            self.follow.set(at_end);
        }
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
            if follow {
                log.list.scroll_to_end();
            }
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
            <Input input_type="search" placeholder="Filter lines" on:input={typed}
                ref={|field: &Element| field.set_attribute("aria-label", "Filter lines").unwrap()} />
            <Label html_for="level">"At least"</Label>
            <Select state={level}>
                <SelectTrigger width="110px" id="level"><SelectValue /></SelectTrigger>
                <SelectContent>
                    {LEVELS.iter().enumerate().map(|(level, name)| view! {
                        <SelectItem value={level.to_string()}>{*name}</SelectItem>
                    }).collect::<Vec<_>>()}
                </SelectContent>
            </Select>
            <Switch state={follow} id="follow" />
            <Label html_for="follow">"Follow"</Label>
        </div>
    }
}

fn app(log: Log) -> ViewNode {
    let document = current_document();
    register_fonts(&document).expect("the bundled fonts are valid");
    document.adopt_stylesheet(&sheet::SHEET).expect("valid CSS");
    create_effect(move || log.follow_where_it_is());
    create_effect(move || log.list.set_stay_at_end(log.follow.get()));
    view! {
        <main class="app">
            {controls(log)}
            <div class="port" role="list" aria-label="Log" tabindex="0" ref={log.list.port}>
                {VirtualFor(
                    log.list,
                    move || log.shown.with(Vec::len),
                    move |row| log.shown.with(|shown| shown[row]),
                    |place| *place,
                    move |place, _| row(log, place),
                )}
            </div>
            <p class="count">{format!("{} of {} lines", log.shown.with(Vec::len), log.lines.with(Vec::len))}</p>
            <p class="problem" role="alert">{log.problem.get().unwrap_or_default()}</p>
        </main>
    }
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
