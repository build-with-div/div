//! How the mouse and the keyboard select the page's text, what a copy takes,
//! how a drag scrolls and how a selection is painted, against pinned
//! Chromium 147.
//!
//! `tools/qualification/capture_text_selection_oracle.py` recorded the
//! selection after every step. Text is in the bundled Ahem font at 20px, so
//! each character is a square and positions are whole pixels everywhere.

use div::prelude::*;
use div::stylesheet;
use div::typed_style::stylesheet::StyleSheet;
use div::{
    EngineOptions, MouseButton, Namespace, Node, PointerInput, PointerInputKind,
    RasterConfiguration, SelectionPoint, SelectionType, ViewportMetrics,
};
use serde_json::{json, Value};
use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

const ORACLE: &str =
    include_str!("../../../tests/fidelity/fixtures/text-selection-v1/chromium-linux.json");

stylesheet!(author {
    ::selection { background: rgb(255,0,0); color: rgb(0,0,255) }
});
stylesheet!(author_alpha {
    ::selection { background: rgba(255,0,0,.5); color: rgb(0,0,255) }
});
stylesheet!(author_color_only {
    ::selection { color: rgb(0,0,255) }
});
stylesheet!(author_background_only {
    ::selection { background-color: rgb(0,160,0) }
});
stylesheet!(author_transparent {
    ::selection { background: transparent }
});
stylesheet!(scoped {
    #s::selection { background: rgb(255,0,0); color: rgb(0,0,255) }
});
stylesheet!(inherited {
    #c::selection { background: rgb(255,0,0); color: rgb(0,0,255) }
});

/// The sheet with a capture's `css`.
fn sheet(style: &str) -> Option<&'static StyleSheet> {
    Some(match style {
        "default" => return None,
        "author" => &author::SHEET,
        "author-alpha" => &author_alpha::SHEET,
        "author-color-only" => &author_color_only::SHEET,
        "author-background-only" => &author_background_only::SHEET,
        "author-transparent" => &author_transparent::SHEET,
        "scoped" => &scoped::SHEET,
        "inherited" => &inherited::SHEET,
        other => panic!("no sheet for {other}"),
    })
}

struct Page {
    document: Document,
    elements: HashMap<String, Element>,
    log: Rc<RefCell<Vec<Value>>>,
}

fn build(
    document: &Document,
    parent: &Element,
    spec: &Value,
    elements: &mut HashMap<String, Element>,
) {
    if let Some(text) = spec.as_str() {
        parent.append_text_node(text).unwrap();
        return;
    }
    let tag = spec["tag"].as_str().unwrap();
    let namespace = match tag {
        "svg" | "rect" => Namespace::Svg,
        _ => Namespace::Html,
    };
    let element = Element::create_ns(document, namespace, tag).unwrap();
    for (name, value) in spec["attributes"].as_object().into_iter().flatten() {
        element
            .set_attribute(name, value.as_str().unwrap())
            .unwrap();
    }
    for name in ["id", "style"] {
        let value = spec[name].as_str().unwrap();
        if !value.is_empty() {
            element.set_attribute(name, value).unwrap();
        }
    }
    parent.append_child(&element).unwrap();
    elements.insert(spec["id"].as_str().unwrap().to_owned(), element.clone());
    for child in spec["children"].as_array().unwrap() {
        build(document, &element, child, elements);
    }
}

fn name_of(node: &Node) -> String {
    match node {
        Node::Element(element) => element
            .get_attribute("id")
            .unwrap()
            .unwrap_or_else(|| node.node_name().unwrap().to_lowercase()),
        Node::Text(text) => {
            let parent = Node::from(text.parent().unwrap().unwrap());
            let index = parent
                .child_nodes()
                .unwrap()
                .iter()
                .position(|child| child.is_same_node(node).unwrap())
                .unwrap();
            format!("{}/{index}", name_of(&parent))
        }
    }
}

/// An end as the capture writes it, with its offset in UTF-16 units.
fn point(point: Option<SelectionPoint>) -> Value {
    let Some(SelectionPoint { node, offset }) = point else {
        return Value::Null;
    };
    let offset = match &node {
        Node::Text(text) => text.data().unwrap()[..offset].encode_utf16().count(),
        Node::Element(_) => offset,
    };
    json!([name_of(&node), offset])
}

/// Every event but `selectstart` and `copy` on a text node goes to its
/// element in Div, which has no events on text.
fn event_target(name: &Value) -> Value {
    json!(name.as_str().unwrap().split('/').next().unwrap())
}

impl Page {
    fn new(spec: &Value, css: Option<&StyleSheet>, cancel: Option<&str>) -> Self {
        let document = Document::with_options(
            ViewportMetrics::from_logical_size(480.0, 320.0, 1.0).unwrap(),
            EngineOptions {
                raster_configuration: if cfg!(target_os = "macos") {
                    RasterConfiguration::macos_grayscale()
                } else {
                    RasterConfiguration::chromium_linux_lcd()
                },
            },
        )
        .unwrap();
        let ahem = include_bytes!("../../div-text/fonts/Ahem.ttf").as_slice();
        document
            .register_font_face(
                std::sync::Arc::<[u8]>::from(ahem),
                FontFaceDescriptor::new("Ahem"),
            )
            .unwrap();
        let body = "margin:0;font:20px/20px Ahem;background:#fff";
        document.body().set_attribute("style", body).unwrap();
        if let Some(sheet) = css {
            document.adopt_stylesheet(sheet).unwrap();
        }
        let mut elements = HashMap::new();
        for child in spec.as_array().unwrap() {
            build(&document, &document.body(), child, &mut elements);
        }
        document.update_all().unwrap();
        let log = Rc::new(RefCell::new(Vec::new()));
        for name in [
            "selectstart",
            "selectionchange",
            "copy",
            "mousedown",
            "mouseup",
            "click",
        ] {
            let log = log.clone();
            document
                .on(name, move |event| {
                    let target = Node::from(event.target().unwrap());
                    let target = match name_of(&target).as_str() {
                        "#document" | "viewport" | "" => "#document".to_owned(),
                        name => name.to_owned(),
                    };
                    log.borrow_mut().push(json!([event.event_type, target]));
                })
                .unwrap();
        }
        if let Some(cancel) = cancel {
            document
                .on(cancel, |event| event.prevent_default())
                .unwrap();
        }
        Self {
            document,
            elements,
            log,
        }
    }

    fn element(&self, id: &str) -> Element {
        self.elements[id].clone()
    }

    fn node(&self, name: &str) -> Node {
        match name.split_once('/') {
            None => self.element(name).into(),
            Some((id, index)) => Node::from(self.element(id)).child_nodes().unwrap()
                [index.parse::<usize>().unwrap()]
            .clone(),
        }
    }

    fn key(&self, key: &str, bits: u64) {
        let modifiers = modifiers(bits);
        for kind in [KeyEventType::Down, KeyEventType::Up] {
            self.document
                .dispatch_key_input(kind, 0, Some(key), None, modifiers)
                .unwrap();
        }
    }

    fn step(&self, step: &Value) {
        let number = |index: usize| step[index].as_f64().unwrap() as f32;
        let kind = match step[0].as_str().unwrap() {
            "key" => return self.key(step[1].as_str().unwrap(), step[2].as_u64().unwrap()),
            "scroll" => {
                let element = self.element(step[1].as_str().unwrap());
                element.scroll_to(0.0, step[2].as_f64().unwrap()).unwrap();
                return;
            }
            "down" => PointerInputKind::Down,
            "up" => PointerInputKind::Up,
            _ => PointerInputKind::Move,
        };
        let mut input = PointerInput::mouse(kind, number(1), number(2));
        if kind == PointerInputKind::Move {
            input = input.with_modifiers(modifiers(step[3].as_u64().unwrap()));
        } else {
            input = input
                .with_click_count(step[3].as_u64().unwrap() as u32)
                .with_modifiers(modifiers(step[4].as_u64().unwrap()))
                .with_button(match step[5].as_str().unwrap() {
                    "left" => MouseButton::Main,
                    "right" => MouseButton::Secondary,
                    _ => MouseButton::Auxiliary,
                });
        }
        self.document.dispatch_pointer_input(input).unwrap();
    }

    /// The selection and the events since the last call.
    fn state(&self) -> Value {
        self.document.dispatch_pending_events().unwrap();
        let selection = self.document.selection();
        json!({
            "type": match selection.selection_type().unwrap() {
                SelectionType::None => "None",
                SelectionType::Caret => "Caret",
                SelectionType::Range => "Range",
            },
            "anchor": point(selection.anchor().unwrap()),
            "focus": point(selection.focus().unwrap()),
            "text": selection.text().unwrap(),
            "events": self.log.borrow_mut().split_off(0),
        })
    }
}

fn modifiers(bits: u64) -> Modifiers {
    let mut modifiers = Modifiers::NONE;
    if bits & 8 != 0 {
        modifiers = modifiers | Modifiers::SHIFT;
    }
    if bits & 2 != 0 {
        modifiers = modifiers | Modifiers::CTRL;
    }
    modifiers
}

fn oracle() -> Value {
    serde_json::from_str(ORACLE).unwrap()
}

/// The fields of a recorded state that Div has.
fn expected(state: &Value) -> Value {
    let events = state["events"].as_array().map_or(Vec::new(), |events| {
        events
            .iter()
            .map(|event| json!([event[0], event_target(&event[1])]))
            .collect()
    });
    json!({
        "type": state["type"],
        "anchor": state["anchor"],
        "focus": state["focus"],
        "text": state["text"],
        "events": events,
    })
}

/// Chromium starts a drag and drop of the selected text there, which takes
/// the pointer: the page sees no `mouseup` and no `click`. Div has no drag
/// and drop of page text.
const NO_TEXT_DRAG: &[&str] = &["all-drag-inside", "all-drag-out"];

/// The end of a selection is before or after a `<canvas>` or an image there.
/// Div's page text holds no such place, so it takes the nearest text.
const NO_PLACE_AT_PICTURES: &[&str] = &[
    "canvas-drag-from-text",
    "image-beside",
    "image-drag-from-text",
];

#[test]
fn selections_are_chromiums() {
    let oracle = oracle();
    let mut differences = Vec::new();
    for (name, scenario) in oracle["scenarios"].as_object().unwrap() {
        let page = &oracle["pages"][scenario["page"].as_str().unwrap()];
        let page = Page::new(page, None, scenario["cancel"].as_str());
        let steps = scenario["steps"].as_array().unwrap();
        if NO_PLACE_AT_PICTURES.contains(&name.as_str()) {
            let differs = steps.iter().enumerate().any(|(index, step)| {
                page.step(step);
                page.state() != expected(&scenario["states"][index])
            });
            assert!(differs, "{name} has no gap");
            continue;
        }
        for (index, step) in steps.iter().enumerate() {
            page.step(step);
            let (mut state, wanted) = (page.state(), expected(&scenario["states"][index]));
            if NO_TEXT_DRAG.contains(&name.as_str()) && step[0] == "up" {
                assert_ne!(state["events"], wanted["events"], "{name} has no gap");
                state["events"] = wanted["events"].clone();
            }
            if state != wanted {
                differences.push(format!("{name} {index} {step}:\n  {state}\n  {wanted}"));
                break;
            }
        }
        page.document.set_clipboard_text("UNTOUCHED").unwrap();
        page.key("c", 2);
        let copied = page.document.clipboard_text().unwrap();
        let wanted = scenario["copied"].as_str().unwrap_or("UNTOUCHED");
        if copied != wanted {
            differences.push(format!("{name} copied {copied:?}, not {wanted:?}"));
        }
    }
    assert!(
        differences.is_empty(),
        "{} differences\n{}",
        differences.len(),
        differences.join("\n")
    );
}

#[test]
fn a_drag_at_an_edge_scrolls() {
    let oracle = oracle();
    for (name, scenario) in oracle["autoscroll"].as_object().unwrap() {
        let page = Page::new(&oracle["pages"]["scroller"], None, None);
        let scroller = page.element("box");
        for step in scenario["steps"].as_array().unwrap() {
            page.step(step);
        }
        let before = scroller.scroll_top().unwrap();
        page.document.begin_frame(16.0).unwrap();
        let step = scroller.scroll_top().unwrap() - before;
        assert_eq!(json!(step as i64), scenario["usual_delta"], "{name}");
        let mut frames = 1;
        while page.document.is_animating().unwrap() {
            frames += 1;
            page.document.begin_frame(16.0 * f64::from(frames)).unwrap();
            assert!(frames < 100, "{name} never ends");
        }
        let top = scroller.scroll_top().unwrap();
        assert_eq!(json!(top as i64), scenario["scroll_top"], "{name}");
        let state = page.state();
        for field in ["type", "anchor", "focus", "text"] {
            assert_eq!(state[field], scenario["state"][field], "{name} {field}");
        }
    }
}

/// The colours where neither letters nor highlights meet: Chromium smooths
/// the columns between two letters.
fn pixel(document: &Document, x: u64, y: u64) -> String {
    let bitmap = document.render_to_bitmap().unwrap();
    let at = y as usize * bitmap.stride() + x as usize * 4;
    let [r, g, b, _] = bitmap.pixels()[at..at + 4] else {
        unreachable!()
    };
    format!("#{r:02x}{g:02x}{b:02x}")
}

#[test]
fn selected_text_is_painted_in_its_colours() {
    let mac =
        include_str!("../../../tests/fidelity/fixtures/text-selection-v1/chromium-macos.json");
    let oracle = if cfg!(target_os = "macos") {
        serde_json::from_str(mac).unwrap()
    } else {
        oracle()
    };
    let mut differences = Vec::new();
    for (style, capture) in oracle["paint"].as_object().unwrap() {
        let page = Page::new(&oracle["paint_page"], sheet(style), None);
        // One page shows every selection, so this repaints what changed too.
        for (name, selection) in capture["selections"].as_object().unwrap() {
            let end = |key: &str| {
                let end = &selection[key];
                let offset = end[1].as_u64().unwrap() as usize;
                (page.node(end[0].as_str().unwrap()), offset)
            };
            let ((anchor, from), (focus, to)) = (end("anchor"), end("focus"));
            page.document
                .selection()
                .set_base_and_extent(anchor, from, focus, to)
                .unwrap();
            let bitmap = page.document.render_to_bitmap().unwrap();
            for row in selection["rows"].as_array().unwrap() {
                let middle = (row[0].as_u64().unwrap() + row[1].as_u64().unwrap()) / 2;
                for run in row[2].as_array().unwrap() {
                    let width = run[1].as_u64().unwrap();
                    if width < 3 {
                        continue;
                    }
                    let x = run[0].as_u64().unwrap();
                    for x in [x + 1, x + width - 2] {
                        let at = middle as usize * bitmap.stride() + x as usize * 4;
                        let own = &bitmap.pixels()[at..at + 3];
                        let own = format!("#{:02x}{:02x}{:02x}", own[0], own[1], own[2]);
                        if run[2] != own.as_str() {
                            differences.push(format!(
                                "{style} {name} at {x},{middle}: {own}, not {}",
                                run[2]
                            ));
                        }
                    }
                }
            }
        }
    }
    assert!(
        differences.is_empty(),
        "{} differences\n{}",
        differences.len(),
        differences.join("\n")
    );
}

/// Letters that stand out of the highlight, above and below it, change with it
/// only if their whole text is selected. The colours are those of Chromium 147
/// on macOS for this page: `K` is the text's black, `B` and `R` the selection's
/// blue letters on red. The engine paints this alike on every system.
#[test]
fn letters_out_of_the_highlight() {
    const PARTLY: [&str; 4] = ["KKKK..KKKK", "KKBBRRBBKK", "KKBBRRBBKK", "KKKK..KKKK"];
    const WHOLLY: [&str; 4] = ["BBBB..BBBB", "BBBBRRBBBB", "BBBBRRBBBB", "BBBB..BBBB"];
    let document = Document::new(300, 300).unwrap();
    let mut descriptor = FontFaceDescriptor::new("Tall");
    descriptor.metric_overrides.ascent = Some(0.4);
    descriptor.metric_overrides.descent = Some(0.1);
    descriptor.metric_overrides.line_gap = Some(0.0);
    let ahem = include_bytes!("../../div-text/fonts/Ahem.ttf").as_slice();
    document
        .register_font_face(std::sync::Arc::<[u8]>::from(ahem), descriptor)
        .unwrap();
    document.adopt_stylesheet(&author::SHEET).unwrap();
    document.body().append_text_node("XX XX").unwrap();
    let text = Node::from(document.body()).child_nodes().unwrap().remove(0);
    for (style, across) in [
        ("margin:40px 0 0;font:40px/20px Tall", true),
        (
            "margin:0 0 0 40px;font:40px/20px Tall;writing-mode:vertical-lr",
            false,
        ),
    ] {
        document.body().set_attribute("style", style).unwrap();
        for (from, to, expected) in [(1, 4, PARTLY), (0, 5, WHOLLY)] {
            let node = text.clone();
            document
                .selection()
                .set_base_and_extent(node.clone(), from, node, to)
                .unwrap();
            let box_ = document.body().bounding_rect().unwrap().unwrap();
            let rows = [-10.0, 5.0, 15.0, 22.0].map(|beyond: f32| {
                (0..10)
                    .map(|column| {
                        let along = column as f32 * 20.0 + 10.0;
                        let (x, y) = if across {
                            (along, box_.y + beyond)
                        } else {
                            // The line's top is its right side.
                            (box_.x + 20.0 - beyond, along)
                        };
                        match pixel(&document, x as u64, y as u64).as_str() {
                            "#000000" => 'K',
                            "#ff0000" => 'R',
                            "#0000ff" => 'B',
                            "#ffffff" => '.',
                            _ => '?',
                        }
                    })
                    .collect::<String>()
            });
            assert_eq!(rows, expected, "{style}, {from} to {to}");
        }
    }
}

#[test]
fn script_selects_and_clears() {
    let oracle = oracle();
    let page = Page::new(&oracle["pages"]["text"], None, None);
    let selection = page.document.selection();
    assert_eq!(selection.selection_type().unwrap(), SelectionType::None);
    selection.select_all_children(&page.element("c")).unwrap();
    assert_eq!(selection.text().unwrap(), "one two three");
    selection.extend(page.node("b/0"), 7).unwrap();
    assert!(selection
        .set_base_and_extent(page.node("a/0"), 0, page.node("a/0"), 99)
        .is_err());
    let highlighted = pixel(&page.document, 290, 42);
    selection.clear().unwrap();
    assert!(selection.is_collapsed().unwrap());
    assert_eq!(selection.text().unwrap(), "");
    assert_ne!(pixel(&page.document, 290, 42), highlighted);
    // With its text gone, the selection is a caret where the text was
    // (`row_with_the_range_goes` in `list-rows-v1`).
    selection.select_all_children(&page.element("a")).unwrap();
    page.element("a").remove().unwrap();
    assert_eq!(selection.selection_type().unwrap(), SelectionType::Caret);
    let place = selection.anchor().unwrap().unwrap();
    let body = Node::from(page.document.body());
    assert!(place.node.is_same_node(&body).unwrap());
    assert_eq!(place.offset, 0);
}

stylesheet!(generated {
    #p::before { content: "aa " }
    #p::after { content: " zz" }
});

/// The box of a pseudo-element is no child in the DOM, so a selection's
/// child index passes over it (DOM, "boundary point").
#[test]
fn offsets_do_not_count_generated_boxes() {
    let spec = json!([{ "id": "p", "tag": "div", "style": "", "children": [
        "one",
        { "id": "b", "tag": "b", "style": "", "children": ["two"] },
    ]}]);
    let page = Page::new(&spec, Some(&generated::SHEET), None);
    let selection = page.document.selection();
    let p = page.element("p");
    selection.set_base_and_extent(&p, 0, &p, 1).unwrap();
    assert_eq!(selection.text().unwrap(), "one");
    selection.set_base_and_extent(&p, 1, &p, 2).unwrap();
    assert_eq!(selection.text().unwrap(), "two");
    assert!(selection.set_base_and_extent(&p, 0, &p, 3).is_err());
    selection.select_all_children(&p).unwrap();
    assert_eq!(selection.text().unwrap(), "onetwo");
}

/// Two turns that cancel out in one 3D scene leave the text where it was
/// (CSS Transforms 2, "3D rendering contexts"), and a drag finds it there.
#[test]
fn a_drag_selects_text_in_a_3d_scene() {
    let spec = json!([{
        "id": "scene", "tag": "div",
        "style": "width:200px;height:20px;transform-style:preserve-3d;transform:rotateY(60deg)",
        "children": [{
            "id": "face", "tag": "div",
            "style": "width:200px;height:20px;transform:rotateY(-60deg)",
            "children": ["one two"],
        }],
    }]);
    let page = Page::new(&spec, None, None);
    page.step(&json!(["down", 82.0, 10.0, 1, 0, "left"]));
    page.step(&json!(["move", 138.0, 10.0, 0]));
    page.step(&json!(["up", 138.0, 10.0, 1, 0, "left"]));
    assert_eq!(page.document.selection().text().unwrap(), "two");
}
