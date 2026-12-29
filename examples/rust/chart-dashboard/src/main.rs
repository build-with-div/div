//! Chart dashboard: an area, a bar, a line and a pie chart, drawn as inline
//! `<svg>` by the app's own [`chart`] module.
//!
//! Point at a chart, or focus it and press the arrow keys, for the values.
//! The legend switches series off and on. The charts follow the width of
//! their cards, and "System" follows the system's light or dark theme.
//!
//! With the `linux` or `windows` feature it opens a window; without one it
//! renders `chart-dashboard-light.png` and `chart-dashboard-dark.png`.

// A release build with a window opens no console on Windows.
#![cfg_attr(
    all(feature = "windows", not(debug_assertions)),
    windows_subsystem = "windows"
)]

mod chart;
mod data;

use std::rc::Rc;

use chart::{cartesian, pie, Chart, Mark, Pie, Series};
use data::{monthly, visitors, YEARS};
use div::prelude::*;
use div::stylesheet;
use div_components::register_fonts;

/// The window's size in CSS pixels.
const SIZE: (f64, f64) = (1100.0, 900.0);

stylesheet!(sheet, "src/dashboard.css");

#[derive(Clone, Copy, PartialEq)]
enum Theme {
    System,
    Light,
    Dark,
}

const VISITORS: Chart = Chart {
    id: "visitors",
    name: "Visitors a day",
    mark: Mark::Area,
    series: &[
        Series::new("Computer", "var(--chart-1)"),
        Series::new("Phone", "var(--chart-3)"),
    ],
    format: whole,
};
const SALES: Chart = Chart {
    id: "sales",
    name: "Sales a month",
    mark: Mark::Bar,
    series: &[
        Series::new("Shop", "var(--chart-1)"),
        Series::new("Online", "var(--chart-2)"),
    ],
    format: |value| format!("${value:.0}k"),
};
const SPEED: Chart = Chart {
    id: "speed",
    name: "Page speed",
    mark: Mark::Line,
    series: &[
        Series::new("Measured", "var(--chart-4)"),
        Series::new("Goal", "var(--muted)").dashed(),
    ],
    format: |value| format!("{value:.0} ms"),
};
const ORDERS: Pie = Pie {
    id: "orders",
    name: "Orders by channel",
    series: &[
        Series::new("Search", "var(--chart-1)"),
        Series::new("Direct", "var(--chart-2)"),
        Series::new("Referral", "var(--chart-3)"),
        Series::new("Social", "var(--chart-4)"),
    ],
    unit: "orders",
    format: whole,
};

/// A whole number with a comma between thousands.
fn whole(value: f64) -> String {
    let digits = format!("{:.0}", value.abs());
    let mut text = String::new();
    if value <= -0.5 {
        text.push('-');
    }
    for (index, digit) in digits.chars().enumerate() {
        if index > 0 && (digits.len() - index) % 3 == 0 {
            text.push(',');
        }
        text.push(digit);
    }
    text
}

/// Buttons of which one is pressed.
fn choices<T: Copy + PartialEq + 'static>(
    name: &'static str,
    options: &[(&'static str, &'static str, T)],
    chosen: Signal<T>,
) -> ViewNode {
    let buttons: Vec<ViewNode> = options
        .iter()
        .map(|&(id, label, value)| {
            view! {
                <button type="button" class="choice" id={id} aria-pressed={chosen.get() == value}
                        on:click={move |_| chosen.set(value)}>{label}</button>
            }
        })
        .collect();
    view! { <div class="choices" role="group" aria-label={name}>{buttons}</div> }
}

fn card(name: &'static str, control: Option<ViewNode>, chart: ViewNode) -> ViewNode {
    view! {
        <section class="card">
            <div class="heading"><h2 class="name">{name}</h2>{control}</div>
            {chart}
        </section>
    }
}

/// Whether the system asks for dark, kept up to date.
fn system_is_dark() -> Signal<bool> {
    let query = current_document()
        .match_media("(prefers-color-scheme: dark)")
        .expect("a valid media query");
    let dark = create_signal(query.matches().expect("the document is there"));
    query
        .on_change(move |event| dark.set(event.matches()))
        .expect("the document is there");
    dark
}

fn dashboard(theme: Theme) -> ViewNode {
    let document = current_document();
    register_fonts(&document).expect("the bundled fonts are valid");
    document
        .adopt_stylesheet(&sheet::SHEET)
        .expect("adopt the style sheet");
    let theme = create_signal(theme);
    let system = system_is_dark();
    let dark = move || match theme.get() {
        Theme::System => system.get(),
        Theme::Light => false,
        Theme::Dark => true,
    };
    let year = create_signal(1_usize);
    let days = create_signal(90_usize);
    let stacked = create_signal(true);

    let years: Vec<_> = ["year-2024", "year-2025", "year-2026"]
        .into_iter()
        .enumerate()
        .map(|(index, id)| (id, YEARS[index].name, index))
        .collect();
    let themes = [
        ("theme-system", "System", Theme::System),
        ("theme-light", "Light", Theme::Light),
        ("theme-dark", "Dark", Theme::Dark),
    ];
    let ranges = [
        ("days-90", "90 days", 90),
        ("days-30", "30 days", 30),
        ("days-7", "7 days", 7),
    ];
    let bars = [("stacked", "Stacked", true), ("grouped", "Grouped", false)];

    let daily = create_memo(move || Rc::new(visitors(&YEARS[year.get()], days.get())));
    let sales = create_memo(move || Rc::new(monthly(&YEARS[year.get()].sales)));
    let speed = create_memo(move || Rc::new(monthly(&YEARS[year.get()].speed)));
    let orders = create_memo(move || Rc::new(YEARS[year.get()].orders.to_vec()));
    let days = choices("Days", &ranges, days);
    let bars = choices("Bars", &bars, stacked);
    view! {
        <main class="app" class:dark={dark()} id="app">
            <header class="header">
                <h1 class="title">"Shop figures"</h1>
                {choices("Year", &years, year)}
                {choices("Theme", &themes, theme)}
            </header>
            <div class="cards">
                {card(VISITORS.name, Some(days), cartesian(VISITORS, daily, create_signal(true)))}
                {card(SALES.name, Some(bars), cartesian(SALES, sales, stacked))}
                {card(SPEED.name, None, cartesian(SPEED, speed, create_signal(false)))}
                {card(ORDERS.name, None, pie(ORDERS, orders))}
            </div>
        </main>
    }
}

#[cfg(any(feature = "linux", feature = "macos", feature = "windows"))]
fn main() -> Result<(), Error> {
    App::builder()
        .title("Chart dashboard")
        .size(LogicalSize::new(SIZE.0, SIZE.1))
        .build()?
        .run(|| dashboard(Theme::System))
}

/// `--frame-times`: what one frame costs while the sales chart's tooltip
/// follows the pointer, split by phase, as the window draws it.
#[cfg(not(any(feature = "linux", feature = "macos", feature = "windows")))]
fn frame_times() -> Result<(), Error> {
    use std::time::{Duration, Instant};
    const FRAMES: usize = 60;
    let mut app = HeadlessApp::new(ViewportMetrics::from_logical_size(SIZE.0, SIZE.1, 1.0)?)?;
    app.mount(|| dashboard(Theme::Light))?;
    for _ in 0..60 {
        app.advance_frame(16.0)?;
    }
    let document = app.document().clone();
    document.render_to_bitmap()?;
    document.set_phase_timing(true)?;
    let plot = document
        .element_by_id("sales")?
        .expect("the sales chart")
        .bounding_rect()?
        .expect("a box");
    let tooltip = document.element_by_id("sales-tooltip")?.expect("a tooltip");
    let y = plot.y + 60.0;
    let mut frames: Vec<[Duration; 8]> = Vec::new();
    let mut stats = document.raster_stats();
    for pass in 0..2 {
        for index in 0..FRAMES {
            // Across the chart, a few pixels a frame, as a hand moves.
            let x = plot.x + 20.0 + (plot.width - 40.0) * index as f32 / FRAMES as f32;
            document.take_phase_times()?;
            let start = Instant::now();
            document.dispatch_mouse_event(
                MouseEventType::Move,
                x,
                y,
                MouseButton::Main,
                Modifiers::NONE,
            )?;
            let input = document.take_phase_times()?;
            app.advance_frame(16.0)?;
            let begin = document.take_phase_times()?;
            let begin_done = Instant::now();
            let bitmap = document.render_to_bitmap()?;
            let render_done = Instant::now();
            let render = document.take_phase_times()?;
            let mut buffer = vec![0u32; (bitmap.width() * bitmap.height()) as usize];
            for (row, line) in bitmap.pixels().chunks(bitmap.stride()).enumerate() {
                let out = &mut buffer[row * bitmap.width() as usize..][..bitmap.width() as usize];
                for (pixel, rgba) in out.iter_mut().zip(line.chunks_exact(4)) {
                    *pixel =
                        u32::from(rgba[0]) << 16 | u32::from(rgba[1]) << 8 | u32::from(rgba[2]);
                }
            }
            std::hint::black_box(&buffer);
            let present_done = Instant::now();
            let all = [input, begin, render];
            let sum = |f: fn(&div::PhaseTimes) -> Duration| all.iter().map(f).sum::<Duration>();
            let engine =
                |p: &div::PhaseTimes| p.style + p.layout + p.paint_recording + p.scene + p.other;
            let row = [
                present_done - start,
                sum(|p| p.style),
                sum(|p| p.layout),
                sum(|p| p.paint_recording),
                sum(|p| p.scene),
                sum(|p| p.other),
                (render_done - begin_done).saturating_sub(engine(&render)),
                present_done - render_done,
            ];
            if pass == 1 {
                frames.push(row);
            }
        }
        if pass == 0 {
            assert!(tooltip.has_class("open")?, "the tooltip shows");
            stats = document.raster_stats();
        }
    }
    let now = document.raster_stats();
    println!(
        "tooltip: {} of {FRAMES} partial frames, {:.1} tiles, {:.0} pixels rastered again per frame",
        now.0 - stats.0,
        (now.1 - stats.1) as f64 / FRAMES as f64,
        (now.2 - stats.2) as f64 / FRAMES as f64
    );
    println!(
        "one tooltip frame's damage: {:?}",
        document.last_render_damage()
    );
    println!("median ms over {FRAMES} frames | total | style | layout | paint recording | scene | engine other | raster | present (copy)");
    let cells: Vec<String> = (0..8)
        .map(|column| {
            let mut values: Vec<Duration> = frames.iter().map(|row| row[column]).collect();
            values.sort();
            format!("{:.2}", values[FRAMES / 2].as_secs_f64() * 1000.0)
        })
        .collect();
    println!("tooltip follows the pointer | {}", cells.join(" | "));
    Ok(())
}

#[cfg(not(any(feature = "linux", feature = "macos", feature = "windows")))]
fn main() -> Result<(), Error> {
    if std::env::args().any(|argument| argument == "--frame-times") {
        return frame_times();
    }
    for (theme, path) in [
        (Theme::Light, "chart-dashboard-light.png"),
        (Theme::Dark, "chart-dashboard-dark.png"),
    ] {
        let mut app = HeadlessApp::new(ViewportMetrics::from_logical_size(SIZE.0, SIZE.1, 1.0)?)?;
        app.mount(|| dashboard(theme))?;
        // Until the marks have come in.
        for _ in 0..40 {
            app.advance_frame(16.0)?;
        }
        app.render_png_to(16.0, path)?;
        println!("Rendered {path}");
    }
    Ok(())
}

#[cfg(test)]
mod tests;
