//! Dashboard: a page made of components, laid out by a style sheet.
//!
//! `#[component]` functions build the parts, the links in the sidebar pick
//! the section, and `For` and `Show` put its figures and details on the
//! page. The rules are in `dashboard.css`. The `chart-dashboard` example has
//! charts.

// Components have names like types.
#![allow(non_snake_case)]

use div::StylePreset;
use div::prelude::*;

stylesheet!(styles, "src/dashboard.css");

const SIZE: (f64, f64) = (1100.0, 720.0);

/// A section of the page, with its figures: a name, a value and the change
/// since last week in per cent.
struct Section {
    name: &'static str,
    metrics: &'static [(&'static str, &'static str, f64)],
}

const SECTIONS: &[Section] = &[
    Section {
        name: "Overview",
        metrics: &[
            ("Users", "12,847", 4.1),
            ("Revenue", "$48.2k", 7.9),
            ("Orders", "1,024", -2.3),
            ("Conversion", "3.4%", 0.2),
        ],
    },
    Section {
        name: "Orders",
        metrics: &[
            ("Open", "87", -11.0),
            ("Shipped", "912", 5.6),
            ("Returned", "25", -3.8),
        ],
    },
    Section {
        name: "Customers",
        metrics: &[("New", "318", 12.4), ("Returning", "2,941", 1.7)],
    },
];

const ACTIVITY: &[(&str, &str)] = &[
    ("New customer: alice@example.com", "2 min ago"),
    ("Order 1024 shipped", "15 min ago"),
    ("Order 1019 returned", "1 hour ago"),
    ("Weekly report sent", "3 hours ago"),
    ("Order 1023 paid", "5 hours ago"),
];

const SERVICES: &[(&str, bool)] = &[("Shop", true), ("Payments", true), ("Email", false)];

#[component]
fn NavItem(index: usize, chosen: Signal<usize>) -> ViewNode {
    view! {
        <li>
            <button aria-current={(chosen.get() == index).then_some("page")}
                on:click={move |_| chosen.set(index)}>
                {SECTIONS[index].name}
            </button>
        </li>
    }
}

#[component]
fn Metric(name: &'static str, value: &'static str, change: f64) -> ViewNode {
    view! {
        <article class="card">
            <h3>{name}</h3>
            <p class="value">{value}</p>
            <p class="change" class:down={change < 0.0}>{format!("{change:+.1}% this week")}</p>
        </article>
    }
}

#[component]
fn Card(title: &'static str, children: Vec<ViewNode>) -> ViewNode {
    view! {
        <section class="card">
            <h2>{title}</h2>
            {children}
        </section>
    }
}

fn activity() -> ViewNode {
    let rows: Vec<ViewNode> = ACTIVITY
        .iter()
        .map(|&(event, time)| view! { <tr><td>{event}</td><td class="time">{time}</td></tr> })
        .collect();
    view! {
        <Card title={"Recent activity"}>
            <table><tbody>{rows}</tbody></table>
        </Card>
    }
}

fn status() -> ViewNode {
    let rows: Vec<ViewNode> = SERVICES
        .iter()
        .map(|&(name, up)| {
            view! {
                <li class="service" class:down={!up}>
                    {name}
                    <span>{if up { "Running" } else { "Not answering" }}</span>
                </li>
            }
        })
        .collect();
    view! { <Card title={"Services"}><ul>{rows}</ul></Card> }
}

fn dashboard() -> ViewNode {
    current_document()
        .adopt_stylesheet(&styles::SHEET)
        .expect("the style sheet applies");
    let chosen = create_signal(0_usize);
    let details = create_signal(true);
    let navigation: Vec<ViewNode> = (0..SECTIONS.len())
        .map(|index| view! { <NavItem index={index} chosen={chosen} /> })
        .collect();
    let metrics = For(
        move || SECTIONS[chosen.get()].metrics.to_vec(),
        move |metric| (chosen.get_untracked(), metric.0),
        |(name, value, change)| {
            view! { <Metric name={name} value={value} change={change} /> }
        },
    );
    // `Show` takes the view for "no" before the view for "yes".
    let panels = Show(
        move || details.get(),
        || ViewNode::Fragment(Vec::new()),
        || view! { <div class="panels">{activity()}{status()}</div> },
    );
    view! {
        <div class="app">
            <nav aria-label="Sections">
                <strong>"Corner Shop"</strong>
                <ul>{navigation}</ul>
            </nav>
            <main>
                <header>
                    <h1>{SECTIONS[chosen.get()].name}</h1>
                    <label>
                        <input type="checkbox" prop:checked={details.get()}
                            on:change={move |_| details.update(|on| *on = !*on)} />
                        "Show details"
                    </label>
                </header>
                <div class="metrics">{metrics}</div>
                {panels}
            </main>
        </div>
    }
}

#[cfg(any(feature = "linux", feature = "macos", feature = "windows"))]
fn main() -> Result<(), Error> {
    App::builder()
        .title("Dashboard")
        .size(LogicalSize::new(SIZE.0, SIZE.1))
        .style_preset(StylePreset::BROWSER)
        .build()?
        .run(dashboard)
}

#[cfg(not(any(feature = "linux", feature = "macos", feature = "windows")))]
fn main() -> Result<(), Error> {
    for (scheme, path) in [
        (div::ColorScheme::Light, "dashboard-light.png"),
        (div::ColorScheme::Dark, "dashboard-dark.png"),
    ] {
        let mut app = HeadlessApp::new(ViewportMetrics::from_logical_size(SIZE.0, SIZE.1, 1.0)?)?;
        app.document().set_style_preset(StylePreset::BROWSER)?;
        app.document().set_color_scheme(scheme)?;
        app.mount(dashboard)?;
        app.render_png_to(0.0, path)?;
        println!("Rendered {path}");
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use div::testing::TestApp;

    fn ui() -> TestApp {
        TestApp::new(LogicalSize::new(SIZE.0, SIZE.1))
            .style_preset(StylePreset::BROWSER)
            .mount(dashboard)
    }

    #[test]
    fn the_sidebar_picks_the_section() {
        let mut ui = ui();
        ui.click(&ui.by_text("Customers"));
        ui.find_by_text("Returning");
        assert!(ui.find_text("Revenue").is_none());
        let current = ui.document().elements_of_kind(ElementTag::Button).unwrap();
        let current: Vec<_> = current
            .iter()
            .map(|link| link.get_attribute("aria-current").unwrap())
            .collect();
        assert_eq!(current, [None, None, Some("page".to_owned())]);
    }

    #[test]
    fn the_details_can_be_hidden() {
        let mut ui = ui();
        ui.click(&ui.by_text("Show details"));
        assert!(ui.find_text("Recent activity").is_none());
        ui.click(&ui.by_text("Show details"));
        ui.find_by_text("Recent activity");
    }
}
