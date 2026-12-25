//! Charts: a line, a bar and a pie chart drawn as inline `<svg>`.
//!
//! The arrows in the header (Lucide icons) and the arrow keys change the
//! year; every chart then changes its shapes' attributes in place. Point at
//! the line chart, a bar or a slice to read its value.
//!
//! With the `linux` or `windows` feature it opens a window; without one it
//! renders `charts.png` headlessly.

mod data;
mod icons;
mod shapes;

use data::{Year, CHANNELS, MONTHS, YEARS};
use div::prelude::*;
use div::stylesheet;
use icons::{icon, ARROW_LEFT, ARROW_RIGHT};
use shapes::{slice, Plot};

/// The window's size in CSS pixels.
const SIZE: (f64, f64) = (1000.0, 720.0);
const LINE: Plot = Plot {
    width: 910.0,
    height: 220.0,
    top: 100.0,
};
const BARS: Plot = Plot {
    width: 460.0,
    height: 180.0,
    top: 60.0,
};

stylesheet!(sheet, "src/charts.css");

/// Keep an attribute of a shape in step with the signals `value` reads.
fn bind(node: ViewNode, name: &'static str, value: impl Fn() -> String + 'static) -> ViewNode {
    if let ViewNode::Element(element) = &node {
        let element = element.downgrade();
        create_effect(move || {
            if let Some(element) = element.upgrade() {
                element
                    .set_attribute(name, &value())
                    .expect("set attribute");
            }
        });
    }
    node
}

fn grid(plot: Plot, steps: usize) -> Vec<ViewNode> {
    (0..=steps)
        .map(|step| {
            let y = plot.height * step as f64 / steps as f64;
            view! { <line class="grid" x2={plot.width} y1={y} y2={y}/> }
        })
        .collect()
}

fn axis(labels: impl IntoIterator<Item = &'static str>) -> ViewNode {
    let ticks: Vec<ViewNode> = labels
        .into_iter()
        .map(|label| view! { <span class="tick">{label}</span> })
        .collect();
    view! { <div class="axis">{ticks}</div> }
}

fn line_chart(year: Memo<&'static Year>) -> ViewNode {
    // The month pointed at.
    let month = create_signal(None::<usize>);
    let reading = move || match month.get() {
        None => "Point at the chart to read a month".to_owned(),
        Some(month) => format!(
            "{}: revenue ${}k, costs ${}k",
            MONTHS[month],
            year.get().revenue[month],
            year.get().costs[month]
        ),
    };
    let area = bind(
        view! { <path fill="url(#revenue-area)"/> },
        "d",
        move || LINE.area(&year.get().revenue),
    );
    let revenue = bind(
        view! { <path id="revenue" class="revenue"/> },
        "d",
        move || LINE.line(&year.get().revenue),
    );
    let costs = bind(view! { <path class="costs"/> }, "d", move || {
        LINE.line(&year.get().costs)
    });
    let dot = |color: &'static str, value: fn(&Year, usize) -> f64| {
        bind(
            view! { <circle class="dot" r="5" fill={color}/> },
            "transform",
            move || {
                let index = month.get().unwrap_or(0);
                let y = LINE.y(value(year.get(), index));
                format!("translate({:.2} {y:.2})", LINE.x(index, 12))
            },
        )
    };
    let dots = [
        dot("#2563eb", |year, month| year.revenue[month]),
        dot("#f59e0b", |year, month| year.costs[month]),
    ];
    let cursor = bind(view! { <path class="cursor"/> }, "d", move || {
        format!(
            "M{:.2},0V{}",
            LINE.x(month.get().unwrap_or(0), 12),
            LINE.height
        )
    });
    let marks = bind(
        view! { <g id="marks" pointer-events="none">{cursor}{Vec::from(dots)}</g> },
        "visibility",
        move || {
            if month.get().is_some() {
                "visible"
            } else {
                "hidden"
            }
            .to_owned()
        },
    );
    let pointed = move |event: &Event| {
        let svg = event.current_target().expect("a listening element");
        if let (Some(pointer), Ok(Some(rect))) = (event.mouse_info(), svg.bounding_rect()) {
            month.set(Some(LINE.index(pointer.client.x - f64::from(rect.x), 12)));
        }
    };
    view! {
        <section class="card">
            <div class="heading">
                <span class="name">"Revenue and costs"</span>
                <span class="muted" id="reading">{reading()}</span>
            </div>
            <svg id="line-chart" width={LINE.width} height={LINE.height}
                 viewBox={format!("0 0 {} {}", LINE.width, LINE.height)} overflow="visible"
                 on:pointermove={pointed} on:pointerleave={move |_| month.set(None)}>
                <defs>
                    <linearGradient id="revenue-area" x2="0" y2="1">
                        <stop offset="0" stop-color="#2563eb" stop-opacity="0.25"/>
                        <stop offset="1" stop-color="#2563eb" stop-opacity="0"/>
                    </linearGradient>
                </defs>
                {grid(LINE, 4)}
                {area}
                {costs}
                {revenue}
                {marks}
            </svg>
            {axis(MONTHS)}
        </section>
    }
}

fn profit(year: &Year, month: usize) -> f64 {
    year.revenue[month] - year.costs[month]
}

fn bar_chart(year: Memo<&'static Year>) -> ViewNode {
    let pointed = create_signal(None::<usize>);
    let bars: Vec<ViewNode> = (0..12)
        .map(|month| {
            let bar = view! {
                <path class="bar" id={format!("bar-{month}")}
                      on:pointerenter={move |_| pointed.set(Some(month))}
                      on:pointerleave={move |_| pointed.set(None)}/>
            };
            bind(bar, "d", move || {
                BARS.bar(month, 12, profit(year.get(), month), 24.0)
            })
        })
        .collect();
    let reading = move || match pointed.get() {
        None => "Thousands of dollars".to_owned(),
        Some(month) => format!("{}: ${}k", MONTHS[month], profit(year.get(), month)),
    };
    view! {
        <section class="card">
            <div class="heading">
                <span class="name">"Profit"</span>
                <span class="muted" id="profit">{reading()}</span>
            </div>
            <svg width={BARS.width} height={BARS.height}>
                {grid(BARS, 3)}
                {bars}
            </svg>
            {axis(MONTHS)}
        </section>
    }
}

fn pie_chart(year: Memo<&'static Year>) -> ViewNode {
    let slices: Vec<ViewNode> = CHANNELS
        .iter()
        .enumerate()
        .map(|(index, (_, color))| {
            bind(
                view! { <path class="slice" fill={color}/> },
                "d",
                move || slice(&year.get().orders, index, 50.0, 90.0),
            )
        })
        .collect();
    let legend: Vec<ViewNode> = CHANNELS
        .iter()
        .enumerate()
        .map(|(index, (name, color))| {
            let share = move || {
                let orders = &year.get().orders;
                100.0 * orders[index] / orders.iter().sum::<f64>()
            };
            view! {
                <div class="legend">
                    <svg class="swatch" viewBox="0 0 1 1"><rect width="1" height="1" fill={color}/></svg>
                    <span>{*name}</span>
                    <span class="muted">{format!("{:.0}%", share())}</span>
                </div>
            }
        })
        .collect();
    view! {
        <section class="card" style:flex-grow="1">
            <div class="heading"><span class="name">"Orders by channel"</span></div>
            <div style:display="flex" style:align-items="center" style:gap="24px">
                <svg id="pie" width="200" height="200" viewBox="-100 -100 200 200">{slices}</svg>
                <div>{legend}</div>
            </div>
        </section>
    }
}

fn application_view(selected: Signal<usize>) -> ViewNode {
    current_document()
        .adopt_stylesheet(&sheet::SHEET)
        .expect("adopt the style sheet");
    let year = create_memo(move || &YEARS[selected.get()]);
    let step = move |by: isize| {
        if let Some(next) = selected.get().checked_add_signed(by) {
            if next < YEARS.len() {
                selected.set(next);
            }
        }
    };
    view! {
        <main class="app">
            <header class="header">
                <h1 class="title">"Shop figures"</h1>
                <button id="previous" class="arrow" aria-label="Previous year"
                        on:click={move |_| step(-1)}>{icon(16.0, ARROW_LEFT)}</button>
                <span class="year" id="year">{year.get().name}</span>
                <button id="next" class="arrow" aria-label="Next year"
                        on:click={move |_| step(1)}>{icon(16.0, ARROW_RIGHT)}</button>
            </header>
            {line_chart(year)}
            <div class="row">
                {bar_chart(year)}
                {pie_chart(year)}
            </div>
        </main>
    }
}

#[cfg(any(feature = "linux", feature = "windows"))]
fn main() -> Result<(), Error> {
    App::builder()
        .title("Div charts")
        .size(LogicalSize::new(SIZE.0, SIZE.1))
        .build()?
        .run(|| application_view(create_signal(1)))
}

#[cfg(not(any(feature = "linux", feature = "windows")))]
fn main() -> Result<(), Error> {
    let mut app = HeadlessApp::new(ViewportMetrics::from_logical_size(SIZE.0, SIZE.1, 1.0)?)?;
    app.mount(|| application_view(create_signal(1)))?;
    app.render_png_to(16.0, "charts.png")?;
    println!("Rendered charts.png");
    Ok(())
}

#[cfg(test)]
mod tests {
    use div::testing::TestApp;
    use div::{Modifiers, Point};

    use super::*;

    /// The color at a point of an element, at scale 1.
    fn pixel(app: &TestApp, id: &str, x: f64, y: f64) -> [u8; 3] {
        let rect = app.by_id(id).bounding_rect().unwrap().unwrap();
        let bitmap = app.document().render_to_bitmap().unwrap();
        let (x, y) = (f64::from(rect.x) + x, f64::from(rect.y) + y);
        let at = y as usize * bitmap.stride() + x as usize * 4;
        bitmap.pixels()[at..at + 3].try_into().unwrap()
    }

    #[test]
    fn the_charts_follow_the_year_and_the_pointer() {
        let year = create_signal(0);
        let mut app =
            TestApp::new(LogicalSize::new(SIZE.0, SIZE.1)).mount(move || application_view(year));
        // August's revenue in 2024 is 38 of 100, and 57 a year later.
        let (x, before, after) = (LINE.x(7, 12), LINE.y(38.0), LINE.y(57.0));
        let blue = [0x25, 0x63, 0xeb];
        assert_eq!(pixel(&app, "line-chart", x, before), blue);
        assert_ne!(pixel(&app, "line-chart", x, after), blue);
        // The first slice, 420 of 950 orders, goes past a third of the ring,
        // and 510 of 1390 does not go past two fifths.
        let turn = std::f64::consts::TAU * 0.4;
        let (pie_x, pie_y) = (100.0 + 70.0 * turn.sin(), 100.0 - 70.0 * turn.cos());
        assert_eq!(pixel(&app, "pie", pie_x, pie_y), blue);

        app.click(&app.by_id("next"));
        assert_eq!(pixel(&app, "line-chart", x, after), blue);
        assert_ne!(pixel(&app, "line-chart", x, before), blue);
        assert_ne!(pixel(&app, "pie", pie_x, pie_y), blue);

        let chart = app.by_id("line-chart").bounding_rect().unwrap().unwrap();
        let at = Point::new(f64::from(chart.x) + x, f64::from(chart.y) + 5.0);
        app.pointer_move(at, Modifiers::NONE);
        assert!(app.find_text("Aug: revenue $57k, costs $42k").is_some());
        app.pointer_move(Point::new(1.0, 1.0), Modifiers::NONE);
        assert!(app.find_text("Aug: revenue $57k, costs $42k").is_none());
    }
}
