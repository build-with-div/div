//! A positioned box with a `fit-content` width is never wider than the space
//! its insets and margins leave, unless its min-content width is: its content
//! wraps instead of running out of the window.
//!
//! The expected rectangles follow from the standards, not from a recording:
//! - CSS Sizing 3, section 2.1: `fit-content` is min(max-content,
//!   max(min-content, stretch)), also as a minimum and as a maximum;
//! - CSS Positioned Layout 3, section 4.1: the space is the containing block
//!   without the insets; automatic insets give it from the static position;
//! - CSS 2.2, section 10.3.7: the widths and automatic margins of positioned
//!   boxes and tables;
//! - HTML, section 15.3.3: the style of `[popover]`.
//!
//! The content is ten floats of 100 by 20 pixels, so no font decides where it
//! wraps: max-content is 1000, min-content 100. A table holds them in one cell.

use div_dom::ElementTag;
use div_engine::{Engine, FontCollection, NodeHandle, ViewportMetrics};
use div_style::{parse_literal, StyleProperty};

struct Case {
    name: &'static str,
    container: &'static str,
    positioned: &'static str,
    floats: usize,
    /// Left, top, width and height of the border box.
    expected: [f32; 4],
}

const CASES: &[Case] = &[
    Case {
        name: "fixed, centred by automatic margins",
        container: "",
        positioned: "position:fixed;left:0;right:0;top:0;bottom:0;margin-left:auto;\
            margin-right:auto;margin-top:auto;margin-bottom:auto;\
            width:fit-content;height:fit-content",
        floats: 10,
        expected: [0.0, 280.0, 800.0, 40.0],
    },
    Case {
        name: "fixed, content narrower than the space",
        container: "",
        positioned: "position:fixed;left:0;right:0;top:0;bottom:0;margin-left:auto;\
            margin-right:auto;margin-top:auto;margin-bottom:auto;\
            width:fit-content;height:fit-content",
        floats: 2,
        expected: [300.0, 290.0, 200.0, 20.0],
    },
    Case {
        name: "two insets",
        container: "position:relative;width:450px;height:300px",
        positioned: "position:absolute;left:30px;right:20px;top:0;width:fit-content",
        floats: 10,
        expected: [30.0, 0.0, 400.0, 60.0],
    },
    Case {
        name: "two insets, margins, borders and padding",
        container: "position:relative;width:450px;height:300px",
        positioned: "position:absolute;left:10px;right:10px;top:0;width:fit-content;\
            margin-left:8px;margin-right:2px;padding-left:4px;padding-right:4px;\
            border-left-style:solid;border-left-width:1px;\
            border-right-style:solid;border-right-width:1px",
        floats: 10,
        expected: [18.0, 0.0, 420.0, 60.0],
    },
    Case {
        name: "left inset only",
        container: "position:relative;width:450px;height:300px",
        positioned: "position:absolute;left:50px;top:0;width:fit-content",
        floats: 10,
        expected: [50.0, 0.0, 400.0, 60.0],
    },
    Case {
        name: "right inset only",
        container: "position:relative;width:450px;height:300px",
        positioned: "position:absolute;right:50px;top:0;width:fit-content",
        floats: 10,
        expected: [0.0, 0.0, 400.0, 60.0],
    },
    Case {
        name: "static position",
        container: "position:relative;width:400px;height:300px;padding-left:50px",
        positioned: "position:absolute;width:fit-content",
        floats: 10,
        expected: [50.0, 0.0, 400.0, 60.0],
    },
    Case {
        name: "static position, right to left",
        container: "position:relative;width:400px;height:300px;padding-right:50px;direction:rtl",
        positioned: "position:absolute;width:fit-content",
        floats: 10,
        expected: [0.0, 0.0, 400.0, 60.0],
    },
    Case {
        name: "static position, centred",
        container: "position:relative;display:flex;justify-content:center;\
            width:400px;height:300px",
        positioned: "position:absolute;width:fit-content",
        floats: 10,
        expected: [0.0, 0.0, 400.0, 60.0],
    },
    Case {
        name: "min-content wider than the space",
        container: "position:relative;width:50px;height:300px",
        positioned: "position:absolute;left:0;right:0;top:0;width:fit-content",
        floats: 10,
        expected: [0.0, 0.0, 100.0, 200.0],
    },
    Case {
        name: "alignment between two insets",
        container: "position:relative;width:450px;height:300px",
        positioned: "position:absolute;left:30px;right:20px;top:0;justify-self:center",
        floats: 10,
        expected: [30.0, 0.0, 400.0, 60.0],
    },
    Case {
        name: "minimum",
        container: "position:relative;width:400px;height:300px",
        positioned: "position:absolute;left:0;top:0;width:50px;min-width:fit-content",
        floats: 10,
        expected: [0.0, 0.0, 400.0, 60.0],
    },
    Case {
        name: "minimum below a smaller maximum",
        container: "position:relative;width:400px;height:300px",
        positioned: "position:absolute;left:0;top:0;width:500px;\
            min-width:fit-content;max-width:300px",
        floats: 2,
        expected: [0.0, 0.0, 300.0, 20.0],
    },
    Case {
        name: "minimum above a smaller maximum",
        container: "position:relative;width:400px;height:300px",
        positioned: "position:absolute;left:0;top:0;width:50px;\
            min-width:fit-content;max-width:300px",
        floats: 10,
        expected: [0.0, 0.0, 400.0, 60.0],
    },
    Case {
        name: "maximum",
        container: "position:relative;width:400px;height:300px",
        positioned: "position:absolute;left:0;top:0;width:2000px;max-width:fit-content",
        floats: 10,
        expected: [0.0, 0.0, 400.0, 60.0],
    },
    Case {
        name: "wrapping flex container",
        container: "",
        positioned: "position:fixed;left:0;right:0;top:0;display:flex;flex-wrap:wrap;\
            width:fit-content",
        floats: 10,
        expected: [0.0, 0.0, 800.0, 40.0],
    },
    Case {
        name: "minimum of a flex container",
        container: "position:relative;width:400px;height:300px",
        positioned: "position:absolute;left:0;top:0;display:flex;flex-wrap:wrap;\
            width:50px;min-width:fit-content",
        floats: 10,
        expected: [0.0, 0.0, 400.0, 60.0],
    },
    Case {
        name: "minimum of a flex container in the flow",
        container: "width:400px;height:300px",
        positioned: "display:flex;flex-wrap:wrap;width:50px;min-width:fit-content",
        floats: 10,
        expected: [0.0, 0.0, 400.0, 60.0],
    },
    Case {
        name: "maximum of a flex container in the flow",
        container: "width:400px;height:300px",
        positioned: "display:flex;flex-wrap:wrap;width:2000px;max-width:fit-content",
        floats: 10,
        expected: [0.0, 0.0, 400.0, 60.0],
    },
    Case {
        name: "table with an automatic width",
        container: "position:relative;width:450px;height:300px",
        positioned: "position:absolute;left:50px;top:0;display:table",
        floats: 10,
        expected: [50.0, 0.0, 400.0, 60.0],
    },
    Case {
        name: "table at the bottom",
        container: "position:relative;width:400px;height:300px",
        positioned: "position:absolute;left:0;bottom:0;display:table",
        floats: 10,
        expected: [0.0, 240.0, 400.0, 60.0],
    },
    Case {
        name: "table centred by automatic margins",
        container: "position:relative;width:400px;height:300px",
        positioned: "position:absolute;left:0;right:0;top:0;bottom:0;display:table;\
            margin-left:auto;margin-right:auto;margin-top:auto;margin-bottom:auto",
        floats: 10,
        expected: [0.0, 120.0, 400.0, 60.0],
    },
    Case {
        name: "narrow table centred by automatic margins",
        container: "position:relative;width:400px;height:300px",
        positioned: "position:absolute;left:0;right:0;top:0;bottom:0;display:table;\
            margin-left:auto;margin-right:auto;margin-top:auto;margin-bottom:auto",
        floats: 2,
        expected: [100.0, 140.0, 200.0, 20.0],
    },
];

fn engine() -> Engine {
    let viewport = ViewportMetrics::from_logical_size(800.0, 600.0, 1.0).unwrap();
    Engine::new_with_font_collection(viewport, FontCollection::deterministic_test()).unwrap()
}

fn child(engine: &mut Engine, parent: NodeHandle, style: &str) -> NodeHandle {
    let node = engine.create_native_element(ElementTag::Div).unwrap();
    engine.append_child(parent, node).unwrap();
    for declaration in style.split(';').filter(|text| !text.trim().is_empty()) {
        let (name, value) = declaration.split_once(':').unwrap();
        let property = StyleProperty::from_css_name(name.trim()).unwrap();
        let value = parse_literal(property, value.trim()).unwrap();
        engine.set_property(node, property, value).unwrap();
    }
    node
}

fn border_box(engine: &mut Engine, node: NodeHandle) -> [f32; 4] {
    let rect = engine.client_rects(node).unwrap()[0];
    [rect.x, rect.y, rect.width, rect.height]
}

#[test]
fn a_fit_content_width_stays_within_the_available_space() {
    let mut wrong = Vec::new();
    for case in CASES {
        let mut engine = engine();
        let root = engine.root();
        let container = child(&mut engine, root, case.container);
        let positioned = child(&mut engine, container, case.positioned);
        let parent = if case.positioned.contains("display:table") {
            child(&mut engine, positioned, "display:table-cell")
        } else {
            positioned
        };
        for _ in 0..case.floats {
            child(&mut engine, parent, "float:left;width:100px;height:20px");
        }
        let actual = border_box(&mut engine, positioned);
        if actual != case.expected {
            let (name, expected) = (case.name, case.expected);
            wrong.push(format!("{name}: {actual:?}, expected {expected:?}"));
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// A popover has no author width here: its own style gives it `inset: 0`,
/// `margin: auto` and `width: fit-content`.
#[test]
fn a_long_paragraph_wraps_in_a_popover() {
    let mut engine = engine();
    let root = engine.root();
    let popover = child(&mut engine, root, "");
    engine.set_attribute(popover, "popover", "manual").unwrap();
    let paragraph = child(&mut engine, popover, "font-size:16px;line-height:20px");
    let text = engine
        .create_text(&"a paragraph of help ".repeat(40))
        .unwrap();
    engine.append_child(paragraph, text).unwrap();
    engine.enter_popover(popover, None, None).unwrap();

    let [x, y, width, height] = border_box(&mut engine, popover);
    assert_eq!((x, width), (0.0, 800.0), "as wide as the window");
    // Border and padding are 3 and 4 pixels on each side.
    let lines = (height - 14.0) / 20.0;
    assert!(lines >= 2.0 && lines.fract() == 0.0, "height {height}");
    assert_eq!(y, (600.0 - height) / 2.0, "centred");
    assert_eq!(
        border_box(&mut engine, paragraph),
        [7.0, y + 7.0, 786.0, height - 14.0]
    );
}
