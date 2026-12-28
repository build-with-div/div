//! Boxes placed against anchors, and container query lengths, as an app uses
//! them: styles from a sheet, anchors that move, and a zoomed page. The places
//! follow from CSS Anchor Positioning 1 by hand; what pinned Chromium does is
//! in `anchor_positioning_oracle.rs`.

use div::prelude::*;
use div::typed_style::stylesheet::StyleSheet;

const SHEET: &str = "
    body { margin: 0 }
    #page { position: relative; width: 400px; height: 300px }
    #button { anchor-name: --button; position: absolute; left: 100px; top: 40px; width: 60px; height: 20px }
    #menu { position: absolute; position-anchor: --button; top: anchor(bottom); left: anchor(left);
            width: anchor-size(width); height: 80px; margin-top: 4px; position-try-fallbacks: --above }
    @position-try --above { top: auto; bottom: anchor(top); margin: 0 0 4px }
    #card { container-type: inline-size; width: 200px; height: 50px }
    #card > div { width: 50cqw; height: 10px }
";

struct Page {
    _app: HeadlessApp,
    document: Document,
}

fn page(scale: f64) -> Page {
    let metrics = ViewportMetrics::from_logical_size(400.0, 300.0, scale).unwrap();
    let mut app = HeadlessApp::new(metrics).unwrap();
    let (sheet, report) = StyleSheet::from_css(SHEET);
    assert!(report.to_string().is_empty(), "{report}");
    app.document().adopt_stylesheet(&sheet).unwrap();
    app.mount(|| {
        view! {
            <div id="page">
                <div id="button"></div>
                <div id="menu"></div>
                <div id="card"><div id="half"></div></div>
            </div>
        }
    })
    .unwrap();
    let document = app.document().clone();
    Page {
        _app: app,
        document,
    }
}

impl Page {
    fn element(&self, id: &str) -> Element {
        self.document.element_by_id(id).unwrap().unwrap()
    }

    fn rect(&self, id: &str) -> [f64; 4] {
        let rect = self.element(id).bounding_rect().unwrap().unwrap();
        [rect.x, rect.y, rect.width, rect.height].map(f64::from)
    }
}

#[test]
fn a_menu_hangs_on_its_button_and_changes_sides_at_the_edge() {
    for scale in [1.0, 1.25, 2.0] {
        let page = page(scale);
        assert_eq!(page.rect("menu"), [100.0, 64.0, 60.0, 80.0], "at {scale}");
        // It follows the button.
        page.element("button").set_style("left", "140px").unwrap();
        assert_eq!(page.rect("menu"), [140.0, 64.0, 60.0, 80.0], "at {scale}");
        // Below the button there is no room, above it there is.
        page.element("button").set_style("top", "240px").unwrap();
        assert_eq!(page.rect("menu"), [140.0, 156.0, 60.0, 80.0], "at {scale}");
        // A wider button gives a wider menu.
        page.element("button").set_style("width", "100px").unwrap();
        assert_eq!(page.rect("menu"), [140.0, 156.0, 100.0, 80.0], "at {scale}");
        // Without room above, the menu goes back below.
        page.element("button").set_style("top", "40px").unwrap();
        assert_eq!(page.rect("menu"), [140.0, 64.0, 100.0, 80.0], "at {scale}");
    }
}

#[test]
fn a_menu_without_its_button_keeps_the_fallback_values() {
    let page = page(1.0);
    page.element("menu")
        .set_style("position-try-fallbacks", "none")
        .unwrap();
    page.element("menu")
        .set_style("left", "anchor(--gone left, 7px)")
        .unwrap();
    assert_eq!(page.rect("menu")[0], 7.0);
    page.element("button").remove().unwrap();
    // `top: anchor(bottom)` is invalid without an anchor, so it is `auto`.
    let [x, y, width, _] = page.rect("menu");
    assert_eq!([x, y, width], [7.0, 4.0, 0.0]);
}

#[test]
fn a_container_query_length_follows_its_container() {
    for scale in [1.0, 1.5] {
        let page = page(scale);
        assert_eq!(page.rect("half")[2], 100.0);
        page.element("card").set_style("width", "300px").unwrap();
        assert_eq!(page.rect("half")[2], 150.0);
        // Without the container it is the viewport's width that counts.
        page.element("card")
            .set_style("container-type", "normal")
            .unwrap();
        assert_eq!(page.rect("half")[2], 200.0);
    }
}

stylesheet!(hint {
    .owner { anchor-name: --owner; position: absolute; left: 50px; top: 250px; width: 40px; height: 20px; }
    .hint { position: absolute; position-anchor: --owner; top: anchor(bottom); left: anchor(left); width: anchor-size(width);
        height: 60px; position-try-fallbacks: --over; }
    @position-try --over { top: auto; bottom: anchor(top); }
    .note { position: absolute; position-anchor: --owner; position-area: right; width: 30px; height: 10px; }
});

/// The same through `stylesheet!`, which reads the sheet at compile time, and
/// through a style attribute.
#[test]
fn a_sheet_of_the_macro_and_a_style_attribute_place_a_box() {
    let metrics = ViewportMetrics::from_logical_size(400.0, 300.0, 1.0).unwrap();
    let mut app = HeadlessApp::new(metrics).unwrap();
    app.document().adopt_stylesheet(&hint::SHEET).unwrap();
    app.mount(|| {
        view! {
            <div style="position: absolute; inset: 0">
                <div class="owner"></div>
                <div id="hint" class="hint"></div>
                <div id="note" class="note"></div>
                <div id="line" style="position: absolute; position-anchor: --owner; top: anchor(top); left: calc(anchor(right) + 5px); width: 3px; height: 3px"></div>
            </div>
        }
    })
    .unwrap();
    let rect = |id: &str| {
        let element = app.document().element_by_id(id).unwrap().unwrap();
        let rect = element.bounding_rect().unwrap().unwrap();
        [rect.x, rect.y, rect.width, rect.height].map(f64::from)
    };
    assert_eq!(rect("hint"), [50.0, 190.0, 40.0, 60.0]);
    assert_eq!(rect("note"), [90.0, 255.0, 30.0, 10.0]);
    assert_eq!(rect("line"), [95.0, 250.0, 3.0, 3.0]);
}

#[test]
fn a_faulty_position_try_rule_is_reported() {
    for sheet in [
        "@position-try below { top: 0 }",
        "@position-try --below { color: red }",
        "@position-try --below { top: 0 !important }",
        "@position-try --below;",
    ] {
        let (_, report) = StyleSheet::from_css(sheet);
        assert!(
            report.to_string().contains("position-try"),
            "{sheet}: {report}"
        );
    }
}

/// Two boxes that are each other's anchors move on with every layout. Section
/// 2.3 takes an anchor only if it is laid out before the box, which is the
/// first of the two in the tree, so the second one follows and the first does
/// not.
#[test]
fn boxes_that_name_each_other_come_to_rest() {
    let metrics = ViewportMetrics::from_logical_size(400.0, 300.0, 1.0).unwrap();
    let mut app = HeadlessApp::new(metrics).unwrap();
    app.mount(|| {
        view! {
            <div style="position: absolute; inset: 0">
                <div id="one" style="position: absolute; anchor-name: --one; left: anchor(--two right, 10px); top: 0; width: 20px; height: 20px"></div>
                <div id="two" style="position: absolute; anchor-name: --two; left: anchor(--one right, 50px); top: 0; width: 20px; height: 20px"></div>
            </div>
        }
    })
    .unwrap();
    let left = |id: &str| {
        let element = app.document().element_by_id(id).unwrap().unwrap();
        f64::from(element.bounding_rect().unwrap().unwrap().x)
    };
    assert_eq!([left("one"), left("two")], [10.0, 30.0]);
}

/// The scroll box's contents end at the menu, and the menu's place depends on
/// whether the box has a scrollbar. However that ends, it has to end soon.
#[test]
fn a_place_that_undoes_itself_does_not_hold_up_the_app() {
    let metrics = ViewportMetrics::from_logical_size(400.0, 300.0, 1.0).unwrap();
    let mut app = HeadlessApp::new(metrics).unwrap();
    app.mount(|| {
        view! {
            <div style="position: relative; overflow: auto; width: 200px; height: 100px">
                <div style="anchor-name: --wide; width: 100%; height: 10px"></div>
                <div style="position: absolute; left: 0; width: 10px; height: 10px; top: calc((anchor-size(--wide width) - 190px) * 20)"></div>
            </div>
        }
    })
    .unwrap();
    app.document().body().bounding_rect().unwrap();
    let (layouts, _) = app.document().update_counts().unwrap();
    assert!((3..10).contains(&layouts), "{layouts} layouts");
    // Nothing changed since, so nothing is laid out.
    app.document().body().bounding_rect().unwrap();
    assert_eq!(app.document().update_counts().unwrap().0, layouts);
}

fn menu_page(menu: &str) -> (HeadlessApp, impl Fn(&str) -> [f64; 4]) {
    let metrics = ViewportMetrics::from_logical_size(400.0, 300.0, 1.0).unwrap();
    let mut app = HeadlessApp::new(metrics).unwrap();
    let (sheet, report) = StyleSheet::from_css(
        "@position-try --above { top: auto; bottom: anchor(top); margin: 0 0 4px }
         #button { anchor-name: --button; position: absolute; left: 100px; top: 240px; width: 60px; height: 20px }
         #menu { position: absolute; position-anchor: --button; left: 0; width: 10px; height: 80px }",
    );
    assert!(report.to_string().is_empty(), "{report}");
    app.document().adopt_stylesheet(&sheet).unwrap();
    let menu = menu.to_owned();
    app.mount(move || {
        view! {
            <div id="block" style="position: absolute; inset: 0">
                <div id="button"></div>
                <div id="menu" style={menu.clone()}></div>
            </div>
        }
    })
    .unwrap();
    let document = app.document().clone();
    let rect = move |id: &str| {
        let element = document.element_by_id(id).unwrap().unwrap();
        element.bounding_rect().unwrap().map_or([0.0; 4], |rect| {
            [rect.x, rect.y, rect.width, rect.height].map(f64::from)
        })
    };
    (app, rect)
}

/// A menu that was above its button because there was no room below opens
/// below it once there is: a box that comes back is placed anew (section 5.4).
#[test]
fn a_menu_that_opens_again_is_placed_anew() {
    let (app, rect) = menu_page("top: anchor(bottom); position-try-fallbacks: --above");
    let element = |id: &str| app.document().element_by_id(id).unwrap().unwrap();
    assert_eq!(rect("menu"), [0.0, 156.0, 10.0, 80.0]);
    // While it is open it stays above, where it still fits.
    element("button").set_style("top", "140px").unwrap();
    assert_eq!(rect("menu"), [0.0, 56.0, 10.0, 80.0]);
    element("menu").set_style("display", "none").unwrap();
    assert_eq!(rect("menu"), [0.0; 4]);
    element("menu").set_style("display", "block").unwrap();
    assert_eq!(rect("menu"), [0.0, 160.0, 10.0, 80.0]);
}

/// The declarations of a `@position-try` rule go over the author's, and under
/// the important ones.
#[test]
fn an_important_declaration_beats_a_fallback() {
    let (_app, rect) = menu_page(
        "top: anchor(bottom) !important; margin-bottom: 9px !important; position-try-fallbacks: --above",
    );
    // `top` stays, and `bottom` comes from the rule, so nothing moves up.
    assert_eq!(rect("menu"), [0.0, 260.0, 10.0, 80.0]);
    let (_app, rect) = menu_page(
        "top: anchor(bottom); margin-bottom: 9px !important; position-try-fallbacks: --above",
    );
    assert_eq!(rect("menu"), [0.0, 151.0, 10.0, 80.0]);
}

/// A popover in the top layer hangs on a button in a scrolled page: above it
/// where there is no room below, also while the page scrolls on, and below it
/// once it opens again with room there.
#[test]
fn a_popover_follows_its_button_in_a_scrolled_page() {
    let metrics = ViewportMetrics::from_logical_size(400.0, 300.0, 1.0).unwrap();
    let mut app = HeadlessApp::new(metrics).unwrap();
    app.mount(|| {
        view! {
            <div style="position: relative; height: 900px">
                <div style="position: absolute; left: 100px; top: 500px; width: 80px; height: 20px; anchor-name: --owner"></div>
            </div>
        }
    })
    .unwrap();
    let document = app.document();
    document.body().set_style("margin", "0").unwrap();
    let popover = Element::create(&document, "div").unwrap();
    popover.set_attribute("popover", "").unwrap();
    popover
        .set_attribute(
            "style",
            "position-anchor: --owner; position-area: bottom span-right; position-try-fallbacks: flip-block; \
             inset: auto; margin: 0; border: 0; padding: 0; width: 50px; height: 60px",
        )
        .unwrap();
    document.body().append_child(&popover).unwrap();
    let place = || {
        let rect = popover.bounding_rect().unwrap().unwrap();
        [rect.x, rect.y].map(f64::from)
    };
    let page = document.document_element();
    page.scroll_to(0.0, 250.0).unwrap();
    popover.show_popover(None).unwrap();
    assert_eq!(place(), [100.0, 190.0]);
    page.scroll_to(0.0, 290.0).unwrap();
    assert_eq!(place(), [100.0, 150.0]);
    popover.hide_popover().unwrap();
    popover.show_popover(None).unwrap();
    assert_eq!(place(), [100.0, 230.0]);
}
