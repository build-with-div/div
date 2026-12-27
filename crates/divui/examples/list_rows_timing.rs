//! Time mounting, reordering and clearing the rows of a `For` in a `ul`.
//!
//! Run it in release: `cargo run --release -p divui --example
//! list_rows_timing [-- RUNS ROWS..]`. Each number is the median of the runs, in
//! milliseconds: the change itself (signal write, DOM edits and the restyle
//! they ask for), then the style and layout update after it. The list is in a
//! scroller of 600 px, as in an app. It is a measurement, not a test.

use div::prelude::*;
use div::stylesheet;
use std::time::Instant;

stylesheet!(plain {
    ul { margin: 0; padding: 0; list-style: none; }
    li { display: flex; gap: 8px; padding: 4px 8px; border-bottom: 1px solid #ddd; }
    li:hover { background-color: #eee; }
    li span { flex: 1; color: #222; }
    li button { color: #a00; }
});

stylesheet!(structural {
    ul { margin: 0; padding: 0; list-style: none; }
    li { display: flex; gap: 8px; padding: 4px 8px; }
    li:nth-child(odd) { background-color: #f4f4f4; }
    li + li { border-top: 1px solid #ddd; }
    li:last-child { border-bottom: 1px solid #ddd; }
    li span { flex: 1; color: #222; }
    li button { color: #a00; }
});

type Step = (&'static str, fn(&mut Vec<u32>));

/// The changes, in order. Each starts from what the one before left.
const STEPS: [Step; 9] = [
    ("append one", |rows| rows.push(1_000_000)),
    ("prepend one", |rows| rows.insert(0, 1_000_001)),
    ("move last to front", |rows| {
        let last = rows.pop().expect("a row");
        rows.insert(0, last);
    }),
    ("swap second and last but one", |rows| {
        let last = rows.len() - 2;
        rows.swap(1, last);
    }),
    ("remove the middle one", |rows| {
        rows.remove(rows.len() / 2);
    }),
    ("append a tenth", |rows| {
        let count = rows.len() as u32 / 10;
        rows.extend((0..count).map(|index| 2_000_000 + index));
    }),
    ("remove every tenth", |rows| {
        let mut index = 0;
        rows.retain(|_| {
            index += 1;
            index % 10 != 0
        });
    }),
    ("reverse", |rows| rows.reverse()),
    ("clear", Vec::clear),
];

fn milliseconds(start: Instant) -> f64 {
    start.elapsed().as_secs_f64() * 1000.0
}

fn median(mut values: Vec<f64>) -> f64 {
    values.sort_by(f64::total_cmp);
    values[values.len() / 2]
}

/// The times of mounting and of each step: the change and the update.
fn run(
    count: u32,
    sheet: Option<&'static std::sync::LazyLock<div::StyleSheet>>,
) -> Vec<(f64, f64)> {
    let viewport = ViewportMetrics::from_logical_size(800.0, 700.0, 1.0).expect("a viewport");
    let mut app = HeadlessApp::new(viewport).expect("a headless app");
    if let Some(sheet) = sheet {
        app.document()
            .adopt_stylesheet(sheet)
            .expect("the sheet is adopted");
    }
    let rows = create_signal((0..count).collect::<Vec<u32>>());
    let mut times = Vec::new();
    let start = Instant::now();
    app.mount(move || {
        view! {
            <div style="height: 600px; overflow-y: auto">
                <ul>
                    {For(
                        move || rows.get(),
                        |id| *id,
                        |id| view! {
                            <li>
                                <span>{format!("Row number {id}")}</span>
                                <button>"Delete"</button>
                            </li>
                        },
                    )}
                </ul>
            </div>
        }
    })
    .expect("the list mounts");
    let mounted = milliseconds(start);
    let start = Instant::now();
    app.advance_frame(16.0).expect("a frame");
    times.push((mounted, milliseconds(start)));
    for (_, step) in STEPS {
        let mut next = rows.get();
        step(&mut next);
        let start = Instant::now();
        rows.set(next);
        let changed = milliseconds(start);
        let start = Instant::now();
        app.advance_frame(16.0).expect("a frame");
        times.push((changed, milliseconds(start)));
    }
    times
}

fn main() {
    let mut arguments = std::env::args()
        .skip(1)
        .map(|count| count.parse::<u32>().expect("a number"));
    let repeats = arguments.next().unwrap_or(5);
    let mut counts: Vec<u32> = arguments.collect();
    if counts.is_empty() {
        counts = vec![1_000, 5_000];
    }
    for count in counts {
        for (name, sheet) in [
            ("no style sheet", None),
            ("style sheet", Some(&plain::SHEET)),
            ("style sheet with sibling rules", Some(&structural::SHEET)),
        ] {
            println!("{count} rows, {name}");
            let runs: Vec<_> = (0..repeats).map(|_| run(count, sheet)).collect();
            let names = std::iter::once("mount").chain(STEPS.iter().map(|(name, _)| *name));
            for (index, name) in names.enumerate() {
                let change = median(runs.iter().map(|run| run[index].0).collect());
                let frame = median(runs.iter().map(|run| run[index].1).collect());
                println!("  {name:<30} {change:>10.2} {frame:>10.2}");
            }
        }
    }
}
