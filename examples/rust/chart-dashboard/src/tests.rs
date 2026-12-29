//! The dashboard through its own controls. The places to look at come from
//! the axis labels, so these tests fail if marks and axes disagree.

use div::testing::TestApp;
use div::{ColorScheme, Modifiers, Point, Rect};

use super::*;

const LIGHT: [[u8; 3]; 4] = [
    [0x25, 0x63, 0xeb],
    [0xf5, 0x9e, 0x0b],
    [0x0d, 0x94, 0x88],
    [0xdb, 0x27, 0x77],
];
const DARK_BLUE: [u8; 3] = [0x60, 0xa5, 0xfa];

fn app(theme: Theme) -> TestApp {
    let size = LogicalSize::new(SIZE.0, 900.0);
    let mut app = TestApp::new(size).mount(move || dashboard(theme));
    settle(&mut app);
    app
}

/// Let every change come to its end.
fn settle(app: &mut TestApp) {
    app.advance_frames((chart::DURATION / 16.0) as usize + 5, 16.0);
}

fn rect(app: &TestApp, id: &str) -> Rect {
    let rect = app.by_id(id).bounding_rect().unwrap();
    rect.unwrap_or_else(|| panic!("{id} has no box"))
}

fn pixel(app: &TestApp, x: f64, y: f64) -> [u8; 3] {
    let bitmap = app.document().render_to_bitmap().unwrap();
    let at = y as usize * bitmap.stride() + x as usize * 4;
    bitmap.pixels()[at..at + 3].try_into().unwrap()
}

/// The axis labels of a chart.
fn labels(app: &TestApp, chart: &str) -> Vec<Element> {
    let mut found = Vec::new();
    let mut open = vec![app.by_id(chart)];
    while let Some(element) = open.pop() {
        let mut child = element.first_child().unwrap();
        while let Some(element) = child {
            child = element.next_sibling().unwrap();
            open.push(element);
        }
        let is = |class| element.has_class(class).unwrap();
        if is("value-label") || is("category-label") {
            found.push(element);
        }
    }
    found
}

/// The middle of the axis label `text` of a chart.
fn label(app: &TestApp, chart: &str, text: &str) -> (f64, f64) {
    let label = labels(app, chart)
        .into_iter()
        .find(|label| label.text_content().unwrap() == text)
        .unwrap_or_else(|| panic!("no label {text} in {chart}"));
    let rect = label.bounding_rect().unwrap().unwrap();
    (
        f64::from(rect.x + rect.width / 2.0),
        f64::from(rect.y + rect.height / 2.0),
    )
}

/// The height of `value` on an axis with the labels `low` and `high`.
fn height(app: &TestApp, chart: &str, low: (&str, f64), high: (&str, f64), value: f64) -> f64 {
    let (bottom, top) = (label(app, chart, low.0).1, label(app, chart, high.0).1);
    bottom + (value - low.1) / (high.1 - low.1) * (top - bottom)
}

#[test]
fn marks_stand_where_the_axes_say() {
    let app = app(Theme::Light);
    // August 2025: 57 thousand in the shop with 46 online on top.
    let x = label(&app, "sales", "Aug").0;
    let y = |value| height(&app, "sales", ("$0k", 0.0), ("$150k", 150.0), value);
    assert_eq!(pixel(&app, x, y(55.0)), LIGHT[0]);
    assert_eq!(pixel(&app, x, y(59.0)), LIGHT[1]);
    assert_eq!(pixel(&app, x, y(101.0)), LIGHT[1]);
    assert_eq!(pixel(&app, x, y(105.5)), [255; 3]);
    // The line goes through March's 301 ms.
    let x = label(&app, "speed", "Mar").0;
    let y = height(&app, "speed", ("240 ms", 240.0), ("320 ms", 320.0), 301.0);
    assert_eq!(pixel(&app, x, y), LIGHT[3]);
    // Search has 510 of 1,390 orders, the first 37% of the ring.
    let pie = rect(&app, "orders");
    let at = |turn: f64| {
        let radius = 0.8 * (f64::from(pie.height) / 2.0 - 6.0);
        let (sin, cos) = (turn * std::f64::consts::TAU).sin_cos();
        let middle_x = f64::from(pie.x + pie.width / 2.0);
        let middle_y = f64::from(pie.y + pie.height / 2.0);
        pixel(&app, middle_x + radius * sin, middle_y - radius * cos)
    };
    assert_eq!(at(0.35), LIGHT[0]);
    assert_eq!(at(0.39), LIGHT[1]);
    assert_eq!(at(0.70), LIGHT[2]);
    assert_eq!(at(0.95), LIGHT[3]);
    assert!(app.find_text("1,390").is_some());
}

#[test]
fn the_tooltip_follows_the_pointer_and_the_keys() {
    let mut app = app(Theme::Light);
    let open = |app: &TestApp| app.by_id("sales-tooltip").has_class("open").unwrap();
    let text = |app: &TestApp| app.by_id("sales-tooltip").text_content().unwrap();
    let plot = rect(&app, "sales");
    let y = f64::from(plot.y) + 60.0;
    assert!(!open(&app));

    let x = label(&app, "sales", "Feb").0;
    app.pointer_move(Point::new(x, y), Modifiers::NONE);
    settle(&mut app);
    assert!(open(&app));
    assert_eq!(text(&app), "FebShop$40kOnline$30k");
    let before = rect(&app, "sales-tooltip");
    app.pointer_move(Point::new(x + 5.0, y + 7.0), Modifiers::NONE);
    settle(&mut app);
    let after = rect(&app, "sales-tooltip");
    assert_eq!((after.x - before.x, after.y - before.y), (5.0, 7.0));

    // At the right edge it goes to the other side of the pointer.
    let x = label(&app, "sales", "Dec").0;
    app.pointer_move(Point::new(x, y), Modifiers::NONE);
    settle(&mut app);
    assert_eq!(text(&app), "DecShop$79kOnline$66k");
    let tooltip = rect(&app, "sales-tooltip");
    assert!(f64::from(tooltip.x + tooltip.width) < x);

    app.pointer_move(Point::new(2.0, 2.0), Modifiers::NONE);
    assert!(!open(&app));
    app.by_id("sales").focus().unwrap();
    app.press(Key::ArrowRight);
    app.press(Key::ArrowRight);
    assert!(open(&app));
    assert!(text(&app).starts_with("Feb"));
    app.press(Key::Escape);
    assert!(!open(&app));
}

#[test]
fn the_legend_and_the_controls_change_the_marks() {
    let mut app = app(Theme::Light);
    app.click(&app.by_id("sales-legend-0"));
    app.pointer_move(Point::new(2.0, 2.0), Modifiers::NONE);
    settle(&mut app);
    // Only online is left, 46 in August, on an axis of its own.
    let x = label(&app, "sales", "Aug").0;
    let y = |value| height(&app, "sales", ("$0k", 0.0), ("$80k", 80.0), value);
    assert_eq!(pixel(&app, x, y(2.0)), LIGHT[1]);
    assert_eq!(pixel(&app, x, y(44.0)), LIGHT[1]);
    assert_eq!(pixel(&app, x, y(48.0)), [255; 3]);

    app.click(&app.by_id("orders-legend-0"));
    settle(&mut app);
    assert!(app.find_text("880").is_some());

    app.click(&app.by_id("days-7"));
    settle(&mut app);
    label(&app, "visitors", "25 Dec");
    label(&app, "visitors", "31 Dec");
}

#[test]
fn the_page_scrolls_only_over_what_it_shows() {
    let app = app(Theme::Light);
    let page = app.by_id("app");
    let (scroll, client) = (page.scroll_height().unwrap(), page.client_height().unwrap());
    assert_eq!(
        scroll, client,
        "the hidden labels that are measured make the page longer"
    );
}

#[test]
fn charts_follow_the_width_of_the_window() {
    let mut app = app(Theme::Light);
    let count = |app: &TestApp| labels(app, "visitors").len();
    let (wide, many) = (rect(&app, "sales").width, count(&app));
    let small = ViewportMetrics::from_logical_size(460.0, 900.0, 1.0).unwrap();
    app.document().set_viewport(small).unwrap();
    settle(&mut app);
    assert!(rect(&app, "sales").width < wide);
    assert!(count(&app) < many);
    // The marks moved with the axes, and every label is in the plot.
    let plot = rect(&app, "sales");
    let shown = labels(&app, "sales");
    let last = shown.iter().map(|label| {
        let rect = label.bounding_rect().unwrap().unwrap();
        rect.x + rect.width
    });
    assert!(last.fold(0.0, f32::max) <= plot.x + plot.width);
    let y = height(&app, "sales", ("$0k", 0.0), ("$150k", 150.0), 20.0);
    let bars: Vec<_> = shown
        .iter()
        .filter(|label| label.has_class("category-label").unwrap())
        .map(|label| label.bounding_rect().unwrap().unwrap())
        .map(|rect| pixel(&app, f64::from(rect.x + rect.width / 2.0), y))
        .collect();
    assert!(bars.len() < 12, "{}", bars.len());
    assert_eq!(bars, vec![LIGHT[0]; bars.len()], "at {y} in {plot:?}");
    let large = ViewportMetrics::from_logical_size(1250.0, 900.0, 1.0).unwrap();
    app.document().set_viewport(large).unwrap();
    settle(&mut app);
    assert!(rect(&app, "sales").width > wide);
}

#[test]
fn the_system_theme_changes_the_colors_of_the_marks() {
    let mut app = app(Theme::System);
    let at = |app: &TestApp| {
        let x = label(app, "sales", "Aug").0;
        let y = height(app, "sales", ("$0k", 0.0), ("$150k", 150.0), 20.0);
        pixel(app, x, y)
    };
    assert_eq!(at(&app), LIGHT[0]);
    app.document().set_color_scheme(ColorScheme::Dark).unwrap();
    settle(&mut app);
    assert_eq!(at(&app), DARK_BLUE);
    assert_eq!(pixel(&app, 4.0, 4.0), [0x09, 0x09, 0x0b]);
    app.click(&app.by_id("theme-light"));
    settle(&mut app);
    assert_eq!(at(&app), LIGHT[0]);
}

/// Every picture of a page that is drawn again and again is the picture a
/// new app draws of it once. Each new app has a thread of its own, so it
/// shares no state of the painter's with the app that keeps drawing.
#[test]
fn every_frame_is_the_picture_of_a_fresh_drawing() {
    let fresh = |theme: Theme, frames: usize| {
        std::thread::spawn(move || {
            let app = frame_app(theme);
            app.advance_frames(frames, 16.0).unwrap();
            app.document().render_to_bitmap().unwrap()
        })
        .join()
        .unwrap()
    };
    for theme in [Theme::Light, Theme::Dark] {
        let app = frame_app(theme);
        for frame in 0..=45 {
            let shown = app.document().render_to_bitmap().unwrap();
            // The marks come in until about frame 38; then the page rests.
            if frame % 9 == 0 {
                let whole = fresh(theme, frame);
                assert_eq!(shown.stride(), whole.stride());
                let rows = shown.pixels().chunks(shown.stride());
                let different: Vec<usize> = rows
                    .zip(whole.pixels().chunks(whole.stride()))
                    .enumerate()
                    .filter_map(|(y, (shown, whole))| (shown != whole).then_some(y))
                    .collect();
                assert!(
                    different.is_empty(),
                    "frame {frame} differs from a fresh drawing in rows {different:?}"
                );
            }
            app.advance_frame(16.0).unwrap();
        }
    }
}

fn frame_app(theme: Theme) -> HeadlessApp {
    let viewport = ViewportMetrics::from_logical_size(SIZE.0, SIZE.1, 1.0).unwrap();
    let mut app = HeadlessApp::new(viewport).unwrap();
    app.mount(move || dashboard(theme)).unwrap();
    app
}

/// After 40 frames, each drawn, the box of every word that shows has ink.
#[test]
fn every_word_is_drawn() {
    const MONTHS: [&str; 12] = [
        "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
    ];
    for theme in [Theme::Light, Theme::Dark] {
        let mut app =
            TestApp::new(LogicalSize::new(SIZE.0, SIZE.1)).mount(move || dashboard(theme));
        for _ in 0..40 {
            app.advance_frames(1, 16.0);
            app.document().render_to_bitmap().unwrap();
        }
        let bitmap = app.document().render_to_bitmap().unwrap();
        let mut drawn = Vec::new();
        let mut open = vec![app.by_id("app")];
        while let Some(element) = open.pop() {
            // These two are in the page without showing.
            if element.has_class("tooltip").unwrap() || element.has_class("ruler").unwrap() {
                continue;
            }
            let first = element.first_child().unwrap();
            let text = element.text_content().unwrap();
            let mut child = first.clone();
            while let Some(element) = child {
                child = element.next_sibling().unwrap();
                open.push(element);
            }
            let Some(rect) = element.bounding_rect().unwrap() else {
                continue;
            };
            let whole = f64::from(rect.y + rect.height) <= SIZE.1;
            if first.is_some() || text.trim().is_empty() || !whole {
                continue;
            }
            let at = |x: usize, y: usize| {
                let start = y * bitmap.stride() + x * 4;
                &bitmap.pixels()[start..start + 4]
            };
            // Inside the box, clear of a button's round corners.
            let (left, top) = (rect.x as usize + 1, rect.y as usize + 4);
            let right = (rect.x + rect.width) as usize - 1;
            let bottom = (rect.y + rect.height) as usize - 4;
            let paper = at(left + 1, top);
            let ink = (top..bottom).any(|y| (left + 1..right - 1).any(|x| at(x, y) != paper));
            assert!(ink, "`{text}` at {rect:?} is missing");
            drawn.push(text);
        }
        let count = |word: &str| drawn.iter().filter(|text| *text == word).count();
        for month in MONTHS {
            assert_eq!(count(month), 2, "{month} in {drawn:?}");
        }
        for word in ["2024", "2025", "2026", "System", "Light", "Dark"] {
            assert_eq!(count(word), 1, "{word} in {drawn:?}");
        }
        let shares = drawn.iter().filter(|text| text.ends_with('%')).count();
        assert_eq!(shares, 4, "{drawn:?}");
    }
}

/// The page looks the same on every system: it brings its fonts and names one
/// of them for every element.
#[test]
fn every_element_asks_for_the_bundled_font() {
    fn check(element: &Element) {
        let style = element.computed_style().unwrap();
        let family = format!("{:?}", style.font_family());
        assert!(family.contains("\"Geist\""), "{family}");
        let mut next = element.first_child().unwrap();
        while let Some(child) = next {
            check(&child);
            next = child.next_sibling().unwrap();
        }
    }
    let app = app(Theme::Light);
    let fonts = app.document().font_collection_stats().unwrap();
    assert_eq!(
        fonts.registered_faces,
        div_components::fonts::BUNDLED_FONTS.len()
    );
    check(&app.by_id("app"));
}

/// A bounded headless profile of the dashboard.
#[test]
#[ignore = "manual frame timing"]
fn frame_times() {
    use std::hash::{DefaultHasher, Hash, Hasher};
    use std::time::Instant;

    let started = Instant::now();
    let viewport = ViewportMetrics::from_logical_size(SIZE.0, SIZE.1, 1.0).unwrap();
    let mut app = HeadlessApp::new(viewport).unwrap();
    app.document().set_phase_timing(true).unwrap();
    app.mount(|| dashboard(Theme::Light)).unwrap();
    eprintln!("mount: {:?}", started.elapsed());
    let doc = app.document();
    for frame in 0..=3 {
        let started = Instant::now();
        if frame > 0 {
            app.advance_frame(16.0).unwrap();
        }
        let advance = started.elapsed();
        let draw_started = Instant::now();
        let bitmap = doc.render_to_bitmap().unwrap();
        let draw = draw_started.elapsed();
        let mut pixels = DefaultHasher::new();
        bitmap.pixels().hash(&mut pixels);
        eprintln!(
            "frame {frame}: advance {advance:?}, draw {draw:?}, {:?}, font totals {:?}, pixels {:016x}",
            doc.take_phase_times().unwrap(),
            doc.font_collection_stats().unwrap(),
            pixels.finish(),
        );
    }
}
