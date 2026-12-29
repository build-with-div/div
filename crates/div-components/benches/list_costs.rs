//! What long lists of styled elements cost, split by phase.
//!
//! Run all cases with `cargo bench -p div-components --bench list_costs`, or
//! name some of them after `--`: `rows`, `class`, `page`, `list`, `board`.
//! Each takes seconds and opens no window. The log viewer example has a case
//! of its own: `cargo test --release -p log-viewer -- --ignored --nocapture`.
//!
//! Numbers are medians of the repetitions, in milliseconds. They compare two
//! builds on one quiet machine and are not a gate.

use std::rc::Rc;
use std::time::Instant;

use div::prelude::*;
use div::{StylePreset, StyleSheet};
use div_components::PRESET;

#[path = "list_costs/rows.rs"]
mod rows;
use rows::*;

fn median(mut times: Vec<f64>) -> f64 {
    times.sort_by(f64::total_cmp);
    times[times.len() / 2]
}

/// Times `step` `count` times and prints the medians: all of it, and the
/// phases of the frames in it.
fn measure(name: &str, app: &HeadlessApp, count: usize, mut step: impl FnMut(usize)) {
    let document = app.document();
    let mut columns: [Vec<f64>; 5] = Default::default();
    for at in 0..count {
        document.take_phase_times().unwrap();
        let start = Instant::now();
        step(at);
        let all = start.elapsed();
        let phases = document.take_phase_times().unwrap();
        let times = [
            all,
            phases.style,
            phases.layout,
            phases.paint_recording,
            phases.scene + phases.other,
        ];
        for (column, time) in columns.iter_mut().zip(times) {
            column.push(time.as_secs_f64() * 1e3);
        }
    }
    let [all, style, layout, record, other] = columns.map(median);
    println!(
        "{name:<44} {all:>9.3}   frame: style {style:.3}, layout {layout:.3}, record {record:.3}, \
         other {other:.3}"
    );
}

/// Fifty rows made and put into a page, and what one element costs.
fn rows() {
    let presets = [
        ("no preset", None),
        ("browser", Some(StylePreset::BROWSER)),
        ("components", Some(PRESET)),
    ];
    for (name, preset) in presets {
        let app = app(preset);
        let document = app.document();
        adopt(document);
        let body = document.body();
        app.advance_frame(16.0).unwrap();
        let kept = std::cell::RefCell::new(Vec::new());
        measure(&format!("rows: 50 rows made, {name}"), &app, 20, |_| {
            let _ = kept.replace((0..50).map(|at| manual_row(document, at)).collect());
        });
        for frame in [false, true] {
            let count = if frame { 5 } else { 20 };
            let mut batches: Vec<_> = (0..count)
                .map(|_| {
                    (0..50)
                        .map(|at| manual_row(document, at))
                        .collect::<Vec<_>>()
                })
                .collect();
            let step = if frame { "append and frame" } else { "append" };
            measure(
                &format!("rows: 50 rows {step}, {name}"),
                &app,
                count,
                |_| {
                    for row in batches.pop().unwrap() {
                        body.append_child(&row).unwrap();
                    }
                    if frame {
                        app.advance_frame(16.0).unwrap();
                    }
                },
            );
        }
    }
}

/// A row made with the document's own methods, as JavaScript would.
fn manual_row(document: &Document, at: usize) -> Element {
    let element = |class: &str, text: Option<&str>| {
        let element = Element::create(document, "div").unwrap();
        element.set_attribute("class", class).unwrap();
        if let Some(text) = text {
            element.set_text(text).unwrap();
        }
        element
    };
    let row = element("row", None);
    let name = NAMES[at % NAMES.len()];
    row.append_child(&element("avatar", Some(&name[..1])))
        .unwrap();
    let words = element("words", None);
    row.append_child(&words).unwrap();
    words.append_child(&element("name", Some(name))).unwrap();
    words
        .append_child(&element("detail", Some(DETAILS[at % DETAILS.len()])))
        .unwrap();
    row.append_child(&element("amount", Some("12.50"))).unwrap();
    row
}

/// A class that changes on one element and on a thousand.
fn class() {
    let app = app(Some(PRESET));
    let document = app.document();
    adopt(document);
    let body = document.body();
    let elements: Vec<Element> = (0..1000)
        .map(|at| {
            let element = Element::create(document, "div").unwrap();
            element.set_text(&at.to_string()).unwrap();
            body.append_child(&element).unwrap();
            element
        })
        .collect();
    app.advance_frame(16.0).unwrap();
    for (name, class) in [
        ("a class no rule names", "unknown"),
        ("color: red", "plain"),
        ("color: var()", "variable"),
    ] {
        for count in [1, 1000] {
            let what = format!("class: {name}, {count} elements");
            measure(&what, &app, 20, |at| {
                let class = if at % 2 == 0 { class } else { "" };
                for element in &elements[..count] {
                    element.set_attribute("class", class).unwrap();
                }
                app.advance_frame(16.0).unwrap();
            });
        }
    }
}

/// Two thousand rows, all in the page.
fn page() {
    for (name, preset) in [("browser", None), ("components", Some(PRESET))] {
        let mut app = app(preset);
        app.document().take_phase_times().unwrap();
        let start = Instant::now();
        app.mount(|| {
            adopt(&current_document());
            view! {
                <div class="port" id="port">
                    {For(|| (0..2000).collect::<Vec<usize>>(), |at| *at, |at| row(at, None))}
                </div>
            }
        })
        .unwrap();
        let made = start.elapsed();
        app.advance_frame(16.0).unwrap();
        let phases = app.document().take_phase_times().unwrap();
        app.document().render_to_bitmap().unwrap();
        println!(
            "page: 2000 rows, {name}: mount {made:.3?} (style {:.1?}, layout \
             {:.1?}, record {:.1?}), with the picture {:.3?} in all",
            phases.style,
            phases.layout,
            phases.paint_recording,
            start.elapsed()
        );
        let port = app.document().element_by_id("port").unwrap().unwrap();
        measure(&format!("page: a scroll step, {name}"), &app, 60, |at| {
            port.scroll_to(0.0, at as f64 * 12.0).unwrap();
            app.advance_frame(16.0).unwrap();
        });
        let first = app
            .document()
            .elements_with_class("name")
            .unwrap()
            .remove(3);
        measure(&format!("page: a text changes, {name}"), &app, 10, |at| {
            first.set_text(&format!("Name {at}")).unwrap();
            app.advance_frame(16.0).unwrap();
        });
        measure(&format!("page: a color changes, {name}"), &app, 10, |at| {
            let color = Color::from_hex(0x2563eb + at as u32 % 2, false);
            first
                .set_property(StyleProperty::Color, StyleValue::Color(color))
                .unwrap();
            app.advance_frame(16.0).unwrap();
        });
    }
}

/// Ten thousand rows, of which the ones in sight have elements.
fn list() {
    const ROW: f64 = 56.0;
    let mut app = app(None);
    app.mount(|| {
        adopt(&current_document());
        let port = create_node_ref();
        let top = create_signal(0.0_f64);
        let window = create_memo(move || {
            let first = (top.get() / ROW) as usize;
            first.saturating_sub(10)..(first + 26).min(10_000)
        });
        view! {
            <div class="port" id="port" ref={port} on:scroll={move |_| {
                top.set(port.get().unwrap().scroll_top().unwrap());
            }}>
                <div class="all" style:height={format!("{}px", 10_000.0 * ROW)}>
                    {For(move || window.get().collect::<Vec<_>>(), |at| *at, move |at| {
                        row(at, Some(format!("{}px", at as f64 * ROW)))
                    })}
                </div>
            </div>
        }
    })
    .unwrap();
    app.advance_frames(3, 16.0).unwrap();
    let port = app.document().element_by_id("port").unwrap().unwrap();
    for (name, by) in [("12 px", 12.0), ("a row", ROW), ("a page", 800.0)] {
        port.scroll_to(0.0, 0.0).unwrap();
        app.advance_frames(3, 16.0).unwrap();
        measure(&format!("list: a scroll step of {name}"), &app, 100, |at| {
            port.scroll_to(0.0, (at + 1) as f64 * by).unwrap();
            app.advance_frame(16.0).unwrap();
        });
    }
}

/// A thousand cells, of which fifty change in each frame.
fn board() {
    let mut app = app(None);
    let cells: Rc<Vec<Signal<usize>>> = Rc::new((0..1000).map(create_signal).collect());
    let shown = cells.clone();
    app.mount(move || {
        adopt(&current_document());
        let cell = move |at: usize| {
            let cell = shown[at];
            view! {
                <div class="cell" style:background-color={GROUNDS[cell.get() % GROUNDS.len()]}>
                    {cell.get() % 1000}
                </div>
            }
        };
        view! { <div class="board">{For(|| (0..1000).collect::<Vec<usize>>(), |at| *at, cell)}</div> }
    })
    .unwrap();
    app.advance_frames(2, 16.0).unwrap();
    measure("board: 50 of 1000 cells change", &app, 100, |at| {
        batch(|| {
            for change in 0..50 {
                cells[(change * 20 + at * 7) % 1000].update(|cell| *cell += 1 + at);
            }
        });
        app.advance_frame(16.0).unwrap();
    });
}

#[path = "list_costs/styles.rs"]
mod styles;

fn main() {
    if let Some(path) = std::env::var_os("DIV_STYLE_DUMP") {
        styles::dump(path);
        return;
    }
    let chosen: Vec<String> = std::env::args()
        .skip(1)
        .filter(|name| !name.starts_with('-'))
        .collect();
    let cases: [(&str, fn()); 5] = [
        ("rows", rows),
        ("class", class),
        ("page", page),
        ("list", list),
        ("board", board),
    ];
    println!("{:<44} {:>9}", "medians", "ms");
    for (name, run) in cases {
        if chosen.is_empty() || chosen.iter().any(|one| one == name) {
            run();
        }
    }
}
