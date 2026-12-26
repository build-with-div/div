//! Conditional, layered and registered rules of style sheets, through the
//! public API (CSS Conditional Rules 3 to 5, CSS Cascade 5, CSS Properties
//! and Values API 1, Selectors 4). Expected values come from the named
//! specification sections.

use std::sync::LazyLock;

use div::prelude::*;
use div::typed_style::{stylesheet::StyleSheet, Color, ComputedStyle};

static RED: LazyLock<Color> = LazyLock::new(|| Color::from_rgba8(255, 0, 0, 255));
static GREEN: LazyLock<Color> = LazyLock::new(|| Color::from_rgba8(0, 128, 0, 255));
static BLUE: LazyLock<Color> = LazyLock::new(|| Color::from_rgba8(0, 0, 255, 255));

fn mounted<V: IntoView>(width: f64, sheet: &StyleSheet, view: impl FnOnce() -> V) -> HeadlessApp {
    let mut app = HeadlessApp::new(viewport(width)).unwrap();
    app.document().adopt_stylesheet(sheet).unwrap();
    app.mount(view).unwrap();
    app
}

fn viewport(width: f64) -> ViewportMetrics {
    ViewportMetrics::from_logical_size(width, 300.0, 1.0).unwrap()
}

fn style(app: &HeadlessApp, class: &str) -> ComputedStyle {
    let element = app.document().elements_with_class(class).unwrap().remove(0);
    element.computed_style().unwrap()
}

fn color(app: &HeadlessApp, class: &str) -> Color {
    style(app, class).color
}

fn pixel(app: &HeadlessApp, x: usize, y: usize) -> [u8; 4] {
    let bitmap = app.render(RenderOptions::default()).unwrap();
    let start = y * bitmap.stride() + x * 4;
    bitmap.pixels()[start..start + 4].try_into().unwrap()
}

// css-conditional-5, section 6: a size query reads the content box of the
// nearest ancestor with containment on the queried axis.
#[test]
fn container_rules_follow_their_container() {
    div::stylesheet!(sheet, "tests/stylesheet/containers.css");
    let app = mounted(600.0, &sheet::SHEET, || {
        view! {
            <div class="wide">
                <div class="plain"><div class="box" /><p class="named">"a"</p></div>
            </div>
        }
    });
    // 300px of content: `box-sizing` is `content-box`. The style of the
    // first frame starts no transition.
    assert_eq!(pixel(&app, 55, 10), [0, 128, 0, 255]);
    assert_eq!(pixel(&app, 55, 2), [0, 0, 255, 255]);
    assert_eq!(color(&app, "named"), *BLUE);
    // An element is not its own container.
    assert_ne!(color(&app, "wide"), *RED);
    app.document().set_viewport(viewport(500.0)).unwrap();
    assert_eq!(style(&app, "wide").container_names, ["card"]);
    assert_eq!(color(&app, "named"), *BLUE);
    app.document().set_viewport(viewport(1000.0)).unwrap();
    assert_ne!(color(&app, "named"), *BLUE);
    // Now narrower than 300px: back to red, through the transition.
    app.document().set_viewport(viewport(500.0)).unwrap();
    app.render(RenderOptions::default()).unwrap();
    assert_eq!(pixel(&app, 55, 2)[2], pixel(&app, 55, 10)[2]);
}

// css-conditional-5, section 6.5: every element is a style container.
#[test]
fn nested_containers_and_style_queries_settle() {
    div::stylesheet!(sheet {
        .outer { container-type: inline-size; width: 400px }
        .inner { container-type: inline-size; width: 100px }
        @container (width > 300px) { .inner { width: 350px; --tone: loud } }
        @container (width: 350px) { .leaf { color: rgb(0, 128, 0) } }
        @container style(--tone: loud) { .other { color: rgb(0, 0, 255) } }
        @container not style(--tone: loud) { .leaf { opacity: 0.5 } }
    });
    let app = mounted(600.0, &sheet::SHEET, || {
        view! {
            <div class="outer"><div class="inner">
                <p class="leaf">"a"</p><p class="other">"b"</p>
            </div></div>
        }
    });
    assert_eq!(color(&app, "leaf"), *GREEN);
    assert_eq!(style(&app, "leaf").opacity, 1.0);
    assert_eq!(color(&app, "other"), *BLUE);
}

// css-cascade-5, section 6.4: a layer's own rules win over its sublayers';
// `!important` turns the order around.
#[test]
fn sublayers_rank_below_their_layer() {
    div::stylesheet!(sheet {
        @layer base { .a { color: rgb(0, 128, 0) } @layer deep { .a { color: rgb(255, 0, 0) } } }
        @layer top.one { .b { color: rgb(255, 0, 0) } }
        @layer top.two { .b { color: rgb(0, 128, 0) } }
        @layer top.one { .b { color: rgb(0, 0, 255) } }
        @layer { .c { color: rgb(0, 128, 0) !important } }
        @layer { .c { color: rgb(255, 0, 0) !important } }
        .c { color: rgb(255, 0, 0) !important }
    });
    let app = mounted(600.0, &sheet::SHEET, || {
        view! { <div><p class="a">"a"</p><p class="b">"b"</p><p class="c">"c"</p></div> }
    });
    for class in ["a", "b", "c"] {
        assert_eq!(color(&app, class), *GREEN, "{class}");
    }
}

// css-cascade-5, section 6.4.3: a layer in an `@media` rule that does not
// match does not count for the order.
#[test]
fn the_order_of_layers_follows_the_media() {
    div::stylesheet!(sheet {
        @media (min-width: 800px) { @layer theme; }
        @layer base { .a { color: rgb(255, 0, 0) } }
        @layer theme { .a { color: rgb(0, 128, 0) } }
    });
    let app = mounted(600.0, &sheet::SHEET, || view! { <p class="a">"a"</p> });
    assert_eq!(color(&app, "a"), *GREEN);
    app.document().set_viewport(viewport(900.0)).unwrap();
    app.render(RenderOptions::default()).unwrap();
    assert_eq!(color(&app, "a"), *RED);
}

// css-properties-values-api-1, sections 2 and 3.
#[test]
fn registered_properties_have_types_and_initial_values() {
    div::stylesheet!(sheet, "tests/stylesheet/registered.css");
    let app = mounted(600.0, &sheet::SHEET, || {
        view! {
            <div>
                <div class="parent"><p class="child">"a"</p><p class="bad">"b"</p></div>
                <p class="alone">"c"</p>
            </div>
        }
    });
    let child = style(&app, "child");
    // `2em` is computed where it is declared; the unregistered one is not.
    assert_eq!(child.width.value(), 40.0);
    assert_eq!(child.height.value(), 20.0);
    assert_eq!(child.color, *GREEN);
    assert_eq!(child.custom_property("--size"), Some("40px"));
    let bad = style(&app, "bad");
    // A value of another type is `unset`: inherited here, or initial.
    assert_eq!(bad.width.value(), 40.0);
    assert_eq!(bad.color, *GREEN);
    assert_eq!(style(&app, "alone").width.value(), 7.0);
}

// Selectors 4, sections 13 and 14, and HTML's `:invalid`.
#[test]
fn counting_and_validity_selectors_match() {
    div::stylesheet!(sheet {
        b, i, input, form { color: rgb(255, 0, 0) }
        b:nth-last-child(2), i:nth-of-type(2), i:last-of-type, b:only-of-type {
            color: rgb(0, 128, 0)
        }
        input:invalid, form:invalid { color: rgb(0, 0, 255) }
        input:valid:not(:optional) { color: rgb(0, 128, 0) }
        :lang(en) { opacity: 0.5 }
    });
    let app = mounted(600.0, &sheet::SHEET, || {
        view! {
            <form class="form">
                <i class="one" /><b class="two" lang="en-GB" /><i class="three" />
                <input class="field" required="" />
            </form>
        }
    });
    assert_eq!(color(&app, "one"), *RED);
    assert_eq!(color(&app, "two"), *GREEN);
    assert_eq!(style(&app, "two").opacity, 0.5);
    assert_eq!(style(&app, "one").opacity, 1.0);
    assert_eq!(color(&app, "three"), *GREEN);
    assert_eq!(color(&app, "field"), *BLUE);
    assert_eq!(color(&app, "form"), *BLUE);
    let field = app
        .document()
        .elements_with_class("field")
        .unwrap()
        .remove(0);
    field.set_control_value("text").unwrap();
    app.render(RenderOptions::default()).unwrap();
    assert_eq!(color(&app, "field"), *GREEN);
    assert_eq!(color(&app, "form"), *RED);
}

const FOREIGN: &str = "\
.a { colr: red; *zoom: 1; color: rgb(0, 128, 0) }
.b, .c:nonsense { color: rgb(255, 0, 0) }
.b:is(p, :nonsense) { color: rgb(0, 128, 0) }
@supports (display: grid) and (not (display: nonsense)) { .d { color: rgb(0, 128, 0) } }
@counter-style thumbs { system: cyclic }
.e { color: rgb(0, 128, 0)";

// CSS Syntax 3, sections 2.2 and 5: what is wrong is left out alone.
#[test]
fn a_sheet_read_at_run_time_keeps_what_a_browser_keeps() {
    let (sheet, report) = StyleSheet::from_css(FOREIGN);
    let app = mounted(600.0, &sheet, || {
        view! {
            <div>
                <p class="a">"a"</p><p class="b">"b"</p><p class="d">"d"</p><p class="e">"e"</p>
            </div>
        }
    });
    for class in ["a", "b", "d", "e"] {
        assert_eq!(color(&app, class), *GREEN, "{class}");
    }
    let places: Vec<_> = report
        .items
        .iter()
        .map(|item| (item.line, item.column))
        .collect();
    assert_eq!(places, [(1, 6), (1, 17), (2, 7), (5, 1)], "{report}");
    assert_eq!(report.unsupported().count(), 1);
    let refused = StyleSheet::parse(FOREIGN).unwrap_err();
    assert!(!refused.is_empty());
    assert!(StyleSheet::parse(".a { color: red }").is_ok());
}

#[test]
fn a_foreign_sheet_compiles_in_browser_mode() {
    div::stylesheet!(browser, foreign {
        .a { colr: red; color: rgb(0, 128, 0) }
        @counter-style thumbs { system: cyclic }
    });
    assert_eq!(foreign::DROPPED.len(), 2);
    assert!(
        foreign::DROPPED[0].contains("colr"),
        "{:?}",
        foreign::DROPPED
    );
    let app = mounted(600.0, &foreign::SHEET, || view! { <p class="a">"a"</p> });
    assert_eq!(color(&app, "a"), *GREEN);
    assert_eq!(foreign::classes::a.as_str(), "a");
}
