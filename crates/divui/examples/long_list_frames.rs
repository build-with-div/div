//! Time the frame after one small change in a long list.
//!
//! Run it in release: `cargo run --release -p divui --example
//! long_list_frames [-- ROWS SHEET CHANGE COUNT]`, with `none`, `plain`, `structural`
//! or `all` for the sheet and the start of a change's name or `all`. Each number is the median of COUNT runs
//! in milliseconds. The columns are the change itself, the whole frame, and
//! the frame's parts: style, layout, paint recording, scene and the rest. The
//! list is in a scroller of 600 px. It is a measurement, not a test.

use div::prelude::*;
use div::stylesheet;
use std::time::Instant;

stylesheet!(plain {
    ul { margin: 0; padding: 0; list-style: none; }
    li { display: flex; gap: 8px; padding: 4px 8px; border-bottom: 1px solid #ddd; }
    li:hover { background-color: #eee; }
    li span { flex: 1; color: #222; }
    li button { color: #a00; }
    li.color { color: #00f; }
    li.color span { color: #00f; }
    li.background { background-color: #ffd; }
    li.tall { padding: 12px 8px; }
});

stylesheet!(structural {
    ul { margin: 0; padding: 0; list-style: none; }
    li { display: flex; gap: 8px; padding: 4px 8px; }
    li:nth-child(odd) { background-color: #f4f4f4; }
    li + li { border-top: 1px solid #ddd; }
    li:last-child { border-bottom: 1px solid #ddd; }
    li:hover { background-color: #eee; }
    li span { flex: 1; color: #222; }
    li button { color: #a00; }
    li.color { color: #00f; }
    li.color span { color: #00f; }
    li.background { background-color: #ffd; }
    li.tall { padding: 12px 8px; }
});

type Sheet = Option<&'static std::sync::LazyLock<div::StyleSheet>>;

const CHANGES: [&str; 7] = [
    "nothing",
    "color",
    "background",
    "text",
    "tall",
    "append",
    "remove",
];

fn milliseconds(start: Instant) -> f64 {
    start.elapsed().as_secs_f64() * 1000.0
}

fn median(mut values: Vec<f64>) -> f64 {
    values.sort_by(f64::total_cmp);
    values[values.len() / 2]
}

#[inline(never)]
fn mount(
    app: &mut HeadlessApp,
    rows: Signal<Vec<u32>>,
    class: Signal<&'static str>,
    text: Signal<u32>,
    changed: u32,
) {
    app.mount(move || {
        view! {
            <div style="height: 600px; overflow-y: auto">
                <ul>
                    {For(
                        move || rows.get(),
                        |id| *id,
                        move |id| if id == changed {
                            view! {
                                <li class={move || class.get()}>
                                    <span>{DynChild(move || format!("Row number {}", text.get()))}</span>
                                    <button>"Delete"</button>
                                </li>
                            }
                        } else {
                            view! {
                                <li>
                                    <span>{format!("Row number {id}")}</span>
                                    <button>"Delete"</button>
                                </li>
                            }
                        },
                    )}
                </ul>
            </div>
        }
    })
    .expect("the list mounts");
}

#[inline(never)]
fn frame(app: &HeadlessApp) {
    app.advance_frame(16.0).expect("a frame");
}

fn run(count: u32, name: &str, sheet: Sheet, only: &str, repeats: usize) {
    let viewport = ViewportMetrics::from_logical_size(800.0, 700.0, 1.0).expect("a viewport");
    let mut app = HeadlessApp::new(viewport).expect("a headless app");
    if let Some(sheet) = sheet {
        app.document()
            .adopt_stylesheet(sheet)
            .expect("the sheet is adopted");
    }
    app.document().set_phase_timing(true).expect("phases");
    let rows = create_signal((0..count).collect::<Vec<u32>>());
    let class = create_signal("");
    let text = create_signal(5_u32);
    let start = Instant::now();
    mount(&mut app, rows, class, text, 5);
    let mounted = milliseconds(start);
    println!(
        "{count} rows, {name}: mounted in {mounted:.1} ms, {:.3} per row",
        mounted / f64::from(count)
    );
    app.document().take_phase_times().expect("phases");
    let row = |label: &str, change: f64, frame: f64| {
        let phases = app.document().take_phase_times().expect("phases");
        let part = |time: std::time::Duration| time.as_secs_f64() * 1000.0;
        [
            change,
            frame,
            part(phases.style),
            part(phases.layout),
            part(phases.paint_recording),
            part(phases.scene),
            part(phases.other),
        ]
        .into_iter()
        .fold(format!("  {label:<12}"), |line, value| {
            format!("{line}{value:>10.2}")
        })
    };
    println!(
        "  {:<12}{:>10}{:>10}{:>10}{:>10}{:>10}{:>10}{:>10}",
        "", "change", "frame", "style", "layout", "record", "scene", "rest"
    );
    let start = Instant::now();
    frame(&app);
    let first = milliseconds(start);
    println!("{}", row("first frame", 0.0, first));
    let start = Instant::now();
    app.render(RenderOptions {
        time_ms: 100.0,
        ..Default::default()
    })
    .expect("a picture");
    println!("{}", row("render", 0.0, milliseconds(start)));
    for change in CHANGES {
        if only != "all" && !change.starts_with(only) {
            continue;
        }
        let mut changes = Vec::new();
        let mut frames = Vec::new();
        let mut parts: [Vec<f64>; 5] = Default::default();
        for index in 0..repeats {
            let on = index % 2 == 0;
            let start = Instant::now();
            match change {
                "color" | "background" | "tall" => class.set(if on { change } else { "" }),
                "text" => text.set(index as u32 + 100),
                "append" => rows.update(|rows| rows.push(1_000_000 + index as u32)),
                "remove" => rows.update(|rows| {
                    rows.remove(rows.len() / 2);
                }),
                _ => {}
            }
            changes.push(milliseconds(start));
            let start = Instant::now();
            frame(&app);
            frames.push(milliseconds(start));
            let phases = app.document().take_phase_times().expect("phases");
            for (part, time) in parts.iter_mut().zip([
                phases.style,
                phases.layout,
                phases.paint_recording,
                phases.scene,
                phases.other,
            ]) {
                part.push(time.as_secs_f64() * 1000.0);
            }
        }
        let mut line = format!("  {change:<12}");
        for values in [changes, frames].into_iter().chain(parts) {
            line += &format!("{:>10.2}", median(values));
        }
        println!("{line}");
    }
}

fn main() {
    let arguments: Vec<String> = std::env::args().skip(1).collect();
    let argument = |index: usize, default: &str| {
        arguments
            .get(index)
            .cloned()
            .unwrap_or_else(|| default.to_owned())
    };
    let counts: Vec<u32> = argument(0, "1000,5000")
        .split(',')
        .map(|count| count.parse().expect("a number of rows"))
        .collect();
    let wanted = argument(1, "all");
    let only = argument(2, "all");
    let repeats = argument(3, "9").parse().expect("a count");
    for count in counts {
        for (name, sheet) in [
            ("none", None),
            ("plain", Some(&plain::SHEET)),
            ("structural", Some(&structural::SHEET)),
        ] {
            if wanted == "all" || wanted == name {
                run(count, name, sheet, &only, repeats);
            }
        }
    }
}
