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
