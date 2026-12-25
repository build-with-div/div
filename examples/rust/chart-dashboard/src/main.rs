//! Chart dashboard: an area, a bar, a line and a pie chart, drawn as inline
//! `<svg>` by the app's own [`chart`] module.
//!
//! Point at a chart, or focus it and press the arrow keys, for the values.
//! The legend switches series off and on. The charts follow the width of
//! their cards, and "System" follows the system's light or dark theme.
//!
//! With the `linux` or `windows` feature it opens a window; without one it
//! renders `chart-dashboard-light.png` and `chart-dashboard-dark.png`.

mod chart;
mod data;

use std::rc::Rc;

use chart::{cartesian, pie, Chart, Mark, Pie, Series};
use data::{monthly, visitors, YEARS};
use div::prelude::*;
use div::stylesheet;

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
    current_document()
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

#[cfg(any(feature = "linux", feature = "windows"))]
fn main() -> Result<(), Error> {
    App::builder()
        .title("Chart dashboard")
        .size(LogicalSize::new(SIZE.0, SIZE.1))
        .build()?
        .run(|| dashboard(Theme::System))
}

#[cfg(not(any(feature = "linux", feature = "windows")))]
fn main() -> Result<(), Error> {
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
