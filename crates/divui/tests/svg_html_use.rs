//! HTML in a `foreignObject` works like HTML next to the `svg`: the same page
//! is built twice, once with a panel in a `foreignObject` and once with the
//! panel as a positioned box in the same place, and both get the same input.
#![cfg(feature = "testing")]

use div::prelude::*;
use div::testing::TestApp;
use div::{AttributeNamespace, Event, LogicalSize, Namespace, Point};
use std::cell::Cell;
use std::rc::Rc;

const PANEL: &str = "box-sizing: border-box; width: 160px; height: 150px; background: #eef; \
                     overflow: hidden; font: 13px/16px sans-serif; color: #123";

struct Panel {
    app: TestApp,
    clicks: Rc<Cell<u32>>,
    /// What moves the panel: the `foreignObject`, or the box.
    outer: Element,
    field: Element,
    button: Element,
    list: Element,
}

fn element(
    document: &Document,
    parent: &Element,
    name: &str,
    attributes: &[(&str, &str)],
) -> Element {
    let element = Element::create(document, name).unwrap();
    for (name, value) in attributes {
        element.set_attribute(name, value).unwrap();
    }
    parent.append_child(&element).unwrap();
    element
}

fn svg(document: &Document, parent: &Element, name: &str, attributes: &[(&str, &str)]) -> Element {
    let element = Element::create_ns(document, Namespace::Svg, name).unwrap();
    for (name, value) in attributes {
        element
            .set_attribute_ns(AttributeNamespace::None, name, value)
            .unwrap();
    }
    parent.append_child(&element).unwrap();
    element
}

impl Panel {
    fn new(in_svg: bool, scale: f64, (x, y): (&str, &str)) -> Self {
        let app = TestApp::new(LogicalSize::new(240.0, 200.0)).scale(scale);
        let document = app.document().clone();
        let body = document.body();
        body.set_attribute("style", "margin: 0; overflow: hidden")
            .unwrap();
        let place = &format!("position: absolute; left: {x}px; top: {y}px;");
        let outer = if in_svg {
            let size = [
                ("width", "240"),
                ("height", "200"),
                ("style", "display: block"),
            ];
            let root = svg(&document, &body, "svg", &size);
            let html = [("x", x), ("y", y), ("width", "160"), ("height", "150")];
            svg(&document, &root, "foreignObject", &html)
        } else {
            element(&document, &body, "div", &[("style", place)])
        };
        let panel = element(&document, &outer, "div", &[("style", PANEL)]);
        let field = element(
            &document,
            &panel,
            "input",
            &[("style", "width: 120px"), ("id", "field")],
        );
        let button = element(&document, &panel, "button", &[("id", "button")]);
        button.append_text_node("Send").unwrap();
        let list = element(
            &document,
            &panel,
            "div",
            &[(
                "style",
                "height: 60px; margin-top: 8px; overflow-y: auto; background: white",
            )],
        );
        for line in 0..12 {
            let row = element(&document, &list, "div", &[]);
            row.append_text_node(&format!("Line {line}")).unwrap();
        }
        let clicks = Rc::new(Cell::new(0));
        let count = clicks.clone();
        app.document()
            .body()
            .on("click", move |event: &Event| {
                let target = event.target().unwrap();
                if target.get_attribute("id").unwrap().as_deref() == Some("button") {
                    count.set(count.get() + 1);
                }
            })
            .unwrap();
        Self {
            app,
            clicks,
            outer,
            field,
            button,
            list,
        }
    }
}

fn run(scale: f64, place: (&str, &str)) {
    let mut panels = [true, false].map(|in_svg| Panel::new(in_svg, scale, place));
    let mut check = |name: &str, step: &mut dyn FnMut(&mut Panel)| {
        let [svg, html] = &mut panels;
        step(svg);
        step(html);
        for (a, b) in [
            (&svg.field, &html.field),
            (&svg.button, &html.button),
            (&svg.list, &html.list),
        ] {
            if name != "gone" {
                assert_eq!(
                    a.bounding_rect().unwrap(),
                    b.bounding_rect().unwrap(),
                    "{name}"
                );
            }
        }
        // The retained frame, of which only what changed is painted.
        let bitmaps = [&svg.app, &html.app].map(|app| app.document().render_to_bitmap().unwrap());
        assert!(bitmaps[0].pixels() == bitmaps[1].pixels(), "{name}");
        let (a, b) = (svg.app.render_png(), html.app.render_png());
        if a != b {
            if let Some(directory) = std::env::var_os("PIXEL_OUT") {
                let directory = std::path::Path::new(&directory);
                std::fs::write(directory.join("in-svg.png"), &a).unwrap();
                std::fs::write(directory.join("as-box.png"), &b).unwrap();
            }
            panic!("{name} at {scale}: the pictures differ");
        }
    };
    check("at first", &mut |_| {});
    check("a click", &mut |panel| {
        let button = panel.button.clone();
        panel.app.click(&button);
        assert_eq!(panel.clicks.get(), 1);
        let named = panel.app.by_role("button", "Send");
        assert!(named.is_same_node(&button).unwrap());
    });
    check("typing", &mut |panel| {
        let field = panel.field.clone();
        panel.app.click(&field);
        panel.app.type_text("Typed");
        assert_eq!(field.control_value().unwrap().as_deref(), Some("Typed"));
    });
    check("the wheel", &mut |panel| {
        let at = panel.app.center_of(&panel.list);
        panel.app.wheel(at, Point::new(0.0, 40.0));
        assert!(panel.list.scroll_top().unwrap() > 0.0);
    });
    check("a finger", &mut |panel| {
        let before = panel.list.scroll_top().unwrap();
        let from = panel.app.center_of(&panel.list);
        panel
            .app
            .touch_drag(from, Point::new(from.x, from.y - 25.0), 5);
        assert!(panel.list.scroll_top().unwrap() > before);
    });
    check("a selection", &mut |panel| {
        let place = panel.list.bounding_rect().unwrap().unwrap();
        let from = Point::new(f64::from(place.x) + 1.0, f64::from(place.y) + 8.0);
        panel
            .app
            .drag(from, Point::new(from.x + 30.0, from.y + 32.0), 4);
        let text = panel.app.document().selection().text().unwrap();
        assert!(text.contains("Line"), "{text:?}");
    });
    check("a changed style", &mut |panel| {
        panel
            .list
            .set_attribute("style", "height: 20px; overflow: hidden; background: #fc0")
            .unwrap();
    });
    check("another place", &mut |panel| {
        if panel.outer.get_attribute("x").unwrap().is_some() {
            panel.outer.set_attribute("x", "40").unwrap();
        } else {
            let style = format!("position: absolute; left: 40px; top: {}px", place.1);
            panel.outer.set_attribute("style", &style).unwrap();
        }
    });
    check("gone", &mut |panel| panel.outer.remove().unwrap());
}

#[test]
fn html_in_svg_works_as_beside_it() {
    run(1.0, ("20", "12"));
}

#[test]
fn html_in_svg_works_as_beside_it_at_twice_the_size() {
    run(2.0, ("20", "12"));
}

#[test]
fn html_in_svg_works_as_beside_it_between_pixels() {
    run(1.0, ("20.4", "10.6"));
    run(1.25, ("20", "10"));
    run(1.25, ("10.4", "10.6"));
    run(1.5, ("20.4", "11"));
}
