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
    .mark { position: absolute; position-anchor: --owner; justify-self: anchor-center; top: anchor(bottom); width: 10px; height: 10px; }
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
                <div id="mark" class="mark"></div>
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
    assert_eq!(rect("mark"), [65.0, 270.0, 10.0, 10.0]);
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
    assert!(popover.bounding_rect().unwrap().is_none());
    popover.show_popover(None).unwrap();
    assert_eq!(place(), [100.0, 230.0]);
}

/// A list of fallbacks can be longer than anyone needs. It ends soon, with a
/// box that fits or with the box's own style.
#[test]
fn a_long_list_of_fallbacks_ends() {
    for (fallbacks, top) in [
        (
            format!("{}, flip-block", vec!["--gone"; 10].join(", ")),
            160.0,
        ),
        (vec!["flip-inline"; 5_000].join(", "), 260.0),
    ] {
        for order in ["normal", "most-height"] {
            let (app, rect) = menu_page(&format!(
                "top: anchor(bottom); margin-bottom: 4px; position-try-order: {order}; position-try-fallbacks: {fallbacks}"
            ));
            assert_eq!(rect("menu")[1], top, "{order}");
            let layouts = app.document().update_counts().unwrap().0;
            assert!(layouts < 40, "{layouts} layouts");
        }
    }
}

/// A declaration that has no place for an anchor's value is dropped, and the
/// one before it stays.
#[test]
fn a_shorthand_without_a_place_for_an_anchor_drops_the_declaration() {
    let element = Element::create(&page(1.0).document, "div").unwrap();
    for (shorthand, value) in [
        ("margin", "anchor(top)"),
        ("padding", "anchor-size(width)"),
        ("border", "anchor(top) solid"),
        ("place-content", "anchor-center"),
        ("flex", "1 1 anchor(top)"),
    ] {
        assert!(
            element.set_style(shorthand, value).is_err(),
            "{shorthand}: {value}"
        );
    }
    for (shorthand, value) in [
        ("margin", "anchor-size(width) 3px"),
        ("inset", "anchor(top) auto auto anchor(left)"),
        ("place-self", "start anchor-center"),
        ("place-items", "anchor-center"),
    ] {
        element.set_style(shorthand, value).unwrap();
    }
}

/// A menu that `display: none` closes has nothing to place, so an update of the
/// page lays it out once, as without the menu.
#[test]
fn a_closed_menu_costs_no_layout() {
    let (app, rect) = menu_page("top: anchor(bottom); position-try-fallbacks: --above");
    let element = |id: &str| app.document().element_by_id(id).unwrap().unwrap();
    let layouts = || app.document().update_counts().unwrap().0;
    assert_eq!(rect("menu"), [0.0, 156.0, 10.0, 80.0]);
    element("menu").set_style("display", "none").unwrap();
    assert_eq!(rect("menu"), [0.0; 4]);
    let before = layouts();
    for left in [120.0, 130.0, 140.0] {
        element("button")
            .set_style("left", &format!("{left}px"))
            .unwrap();
        assert_eq!(rect("button")[0], left);
    }
    assert_eq!(layouts() - before, 3);
}

/// What lies under the pointer follows a layout that only the search for the
/// menu's place made, and a box inside a hidden menu shows again with it.
#[test]
fn a_menu_that_was_hidden_and_closed_shows_its_contents_again() {
    let metrics = ViewportMetrics::from_logical_size(400.0, 300.0, 1.0).unwrap();
    let mut app = HeadlessApp::new(metrics).unwrap();
    app.mount(|| {
        view! {
            <div style="position: absolute; inset: 0">
                <div id="list" style="overflow: auto; width: 200px; height: 100px">
                    <div style="anchor-name: --row; width: 50px; height: 20px"></div>
                    <div style="height: 500px"></div>
                </div>
                <div id="layer">
                    <div id="menu" style="position: absolute; position-anchor: --row; position-area: right; width: 40px; height: 20px">
                        <div id="item" style="width: 40px; height: 20px"></div>
                    </div>
                </div>
            </div>
        }
    })
    .unwrap();
    let document = app.document().clone();
    let element = |id: &str| document.element_by_id(id).unwrap().unwrap();
    let on_item = |x: f32, y: f32| {
        let hit = document.hit_test(x, y).unwrap();
        hit.is_some_and(|hit| hit.is_same_node(&element("item")).unwrap())
    };
    assert!(on_item(70.0, 10.0));
    element("list").scroll_to(0.0, 60.0).unwrap();
    assert!(!on_item(70.0, 10.0));
    element("layer").set_style("display", "none").unwrap();
    assert!(!on_item(70.0, 10.0));
    element("list").scroll_to(0.0, 0.0).unwrap();
    element("layer").set_style("display", "block").unwrap();
    assert!(on_item(70.0, 10.0));
    // The row moves, and the menu with it.
    element("list").set_style("margin-top", "50px").unwrap();
    assert!(!on_item(70.0, 10.0));
    assert!(on_item(70.0, 60.0));
}

/// A name that every row of a list gives again: each menu takes the button of
/// its own row, which is its containing block.
#[test]
fn rows_that_share_a_name_keep_to_themselves() {
    let metrics = ViewportMetrics::from_logical_size(400.0, 300.0, 1.0).unwrap();
    let mut app = HeadlessApp::new(metrics).unwrap();
    app.mount(|| {
        view! {
            <div style="position: absolute; inset: 0">
                <div class="row" style="position: relative; height: 30px">
                    <div style="anchor-name: --button; width: 50px; height: 20px"></div>
                    <div class="menu" style="position: absolute; position-anchor: --button; position-area: right center; width: 9px; height: 9px"></div>
                </div>
                <div class="row" style="position: relative; height: 30px">
                    <div style="anchor-name: --button; width: 70px; height: 20px"></div>
                    <div class="menu" style="position: absolute; position-anchor: --button; position-area: right center; width: 9px; height: 9px"></div>
                </div>
                <div class="row" style="position: relative; height: 30px">
                    <div class="menu" style="position: absolute; position-anchor: --button; left: anchor(right, 3px); top: 0; width: 9px; height: 9px"></div>
                </div>
            </div>
        }
    })
    .unwrap();
    let menus = app.document().elements_with_class("menu").unwrap();
    let places: Vec<_> = menus
        .iter()
        .map(|menu| menu.bounding_rect().unwrap().unwrap())
        .map(|rect| [rect.x, rect.y].map(f64::from))
        .collect();
    assert_eq!(places, [[50.0, 5.5], [70.0, 35.5], [3.0, 60.0]]);
}

/// While a transition moves the button, the menu is beside it in every frame,
/// the first and the last included.
#[test]
fn a_menu_stays_at_a_button_that_a_transition_moves() {
    for menu in [
        "top: anchor(bottom); left: anchor(left)",
        "position-area: bottom span-right",
    ] {
        let (app, rect) = menu_page(menu);
        let document = app.document();
        let element = |id: &str| document.element_by_id(id).unwrap().unwrap();
        element("button")
            .set_style("transition", "left 200ms linear")
            .unwrap();
        element("menu").set_style("inset", "auto").unwrap();
        for declaration in menu.split(';') {
            let (name, value) = declaration.split_once(':').unwrap();
            element("menu")
                .set_style(name.trim(), value.trim())
                .unwrap();
        }
        document.advance_time(0.0).unwrap();
        assert_eq!((rect("button")[0], rect("menu")[0]), (100.0, 100.0));
        element("button").set_style("left", "140px").unwrap();
        assert_eq!(
            (rect("button")[0], rect("menu")[0]),
            (100.0, 100.0),
            "{menu}"
        );
        let mut seen = Vec::new();
        for time in [16.0, 66.0, 116.0, 216.0, 300.0] {
            document.advance_time(time).unwrap();
            assert_eq!(rect("button")[0], rect("menu")[0], "{menu} at {time}");
            seen.push(rect("menu")[0]);
        }
        assert!(
            seen.iter().any(|left| (101.0..139.0).contains(left)),
            "{seen:?}"
        );
        assert_eq!(seen.last(), Some(&140.0));
    }
}

/// Without a container the window counts, also after its size has changed.
#[test]
fn lengths_and_places_follow_the_window() {
    let page = page(1.0);
    page.element("card")
        .set_style("container-type", "normal")
        .unwrap();
    page.element("page").set_style("width", "50cqw").unwrap();
    page.element("page").set_style("height", "100cqh").unwrap();
    assert_eq!(page.rect("page")[2..], [200.0, 300.0]);
    assert_eq!(page.rect("menu"), [100.0, 64.0, 60.0, 80.0]);
    page.document
        .set_viewport(ViewportMetrics::from_logical_size(300.0, 140.0, 1.0).unwrap())
        .unwrap();
    assert_eq!(page.rect("page")[2..], [150.0, 140.0]);
    assert_eq!(page.rect("half")[2], 150.0);
    // Below the button there is no room for the menu now, and above it
    // neither, so it stays.
    assert_eq!(page.rect("menu"), [100.0, 64.0, 60.0, 80.0]);
}
