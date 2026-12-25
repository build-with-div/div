//! Text ranges and caret positions against pinned Chromium 147.
//!
//! `tools/qualification/capture_editor_oracle.py` recorded
//! `Range.getClientRects()` for ranges of thirteen boxes set in Ahem, and
//! `document.caretPositionFromPoint()` over a grid of points. This builds the
//! same boxes and asks the same questions.

use div::prelude::*;
use serde_json::Value;

const ORACLE: &str =
    include_str!("../../../tests/fidelity/fixtures/editor-v1/text-range-linux.json");

/// Chrome lets the space at the end of a `pre-wrap` line hang, so "ab  cd "
/// fits a line of six characters. Div breaks before "cd". What this box gives
/// differs until layout does that too.
const GAP: &str = "pre-wrap";

/// Chrome rounds a font's ascent and descent before it places a text box. Div
/// keeps the fractions, so tops and heights differ at these font sizes, and
/// only the horizontal edges are compared.
const FRACTIONAL: [&str; 3] = ["size-13", "size-12.5", "size-10.3"];

struct Page {
    document: Document,
    /// Each box's name with its text nodes in tree order.
    boxes: Vec<(String, Vec<TextNode>)>,
}

fn styled(document: &Document, tag: &str, style: &str) -> Element {
    let element = Element::create(document, tag).unwrap();
    element.set_attribute("style", style).unwrap();
    element
}

fn page(oracle: &Value) -> Page {
    let document = Document::new(400, 400).unwrap();
    let ahem = include_bytes!("../../div-text/fonts/Ahem.ttf").as_slice();
    document
        .register_font_face(
            std::sync::Arc::<[u8]>::from(ahem),
            FontFaceDescriptor::new("Ahem"),
        )
        .unwrap();
    let body = document.body();
    body.set_attribute("style", "margin:0").unwrap();
    let base = oracle["base"].as_str().unwrap();
    let mut boxes = Vec::new();
    // The ranges come in document order; the object's names don't.
    let mut names: Vec<&str> = Vec::new();
    for range in oracle["ranges"].as_array().unwrap() {
        let name = range["box"].as_str().unwrap();
        if names.last() != Some(&name) {
            names.push(name);
        }
    }
    for name in names {
        let parts = &oracle["boxes"][name];
        let style = format!("{base};{}", parts[0].as_str().unwrap());
        let element = styled(&document, "div", &style);
        body.append_child(&element).unwrap();
        let mut nodes = Vec::new();
        for part in parts[1].as_array().unwrap() {
            let (parent, text) = match part.as_str() {
                Some(text) => (element.clone(), text),
                None => {
                    let span = styled(&document, "span", part[0].as_str().unwrap());
                    element.append_child(&span).unwrap();
                    (span, part[1].as_str().unwrap())
                }
            };
            let node = document.create_text_node(text).unwrap();
            parent.append_node(node.clone()).unwrap();
            nodes.push(node);
        }
        boxes.push((name.to_owned(), nodes));
    }
    Page { document, boxes }
}

#[test]
#[cfg_attr(
    not(target_os = "linux"),
    ignore = "linux-oracle: FreeType fractional advance of loaded Ahem"
)]
fn ranges_have_the_rectangles_chrome_gives_them() {
    let oracle: Value = serde_json::from_str(ORACLE).unwrap();
    let page = page(&oracle);
    let (mut wrong, mut gaps) = (Vec::new(), 0);
    let ranges = oracle["ranges"].as_array().unwrap();
    for range in ranges {
        let name = range["box"].as_str().unwrap();
        let nodes = &page.boxes.iter().find(|it| it.0 == name).unwrap().1;
        let node = &nodes[range["text"].as_u64().unwrap() as usize];
        let end = |key: &str| range[key].as_u64().unwrap() as usize;
        let found: Vec<[f64; 4]> = node
            .range_client_rects(end("start")..end("end"))
            .unwrap()
            .iter()
            .map(|it| [it.x, it.y, it.width, it.height].map(f64::from))
            .collect();
        let expected: Vec<[f64; 4]> = serde_json::from_value(range["rects"].clone()).unwrap();
        let across = |rects: &[[f64; 4]]| -> Vec<[f64; 2]> {
            rects.iter().map(|it| [it[0], it[2]]).collect()
        };
        if FRACTIONAL.contains(&name) && found != expected {
            gaps += 1;
            if across(&found) == across(&expected) {
                continue;
            }
        }
        if found != expected {
            if name == GAP {
                gaps += 1;
                continue;
            }
            wrong.push(format!("{range}\n    found {found:?}"));
        }
    }
    assert!(
        wrong.is_empty(),
        "{} of {} ranges differ:\n{}",
        wrong.len(),
        ranges.len(),
        wrong[..wrong.len().min(40)].join("\n")
    );
    assert!(gaps > 0, "the gap is closed: remove GAP");
}

#[test]
fn points_have_the_caret_positions_chrome_gives_them() {
    let oracle: Value = serde_json::from_str(ORACLE).unwrap();
    let page = page(&oracle);
    let (mut wrong, mut gaps) = (Vec::new(), 0);
    let points = oracle["points"].as_array().unwrap();
    for point in points {
        let coordinate = |key: &str| point[key].as_f64().unwrap() as f32;
        let found = page
            .document
            .caret_position_from_point(coordinate("x"), coordinate("y"))
            .unwrap();
        let found = found.map(|found| {
            let node = Node::from(found.node);
            let (name, index) = page
                .boxes
                .iter()
                .find_map(|(name, nodes)| {
                    let same = |it: &TextNode| node.is_same_node(&it.clone().into()).unwrap();
                    Some((name, nodes.iter().position(same)?))
                })
                .unwrap();
            serde_json::json!([name, index, found.offset])
        });
        if found.clone().unwrap_or(Value::Null) != point["found"] {
            if point["found"][0] == GAP {
                gaps += 1;
                continue;
            }
            wrong.push(format!("{point}\n    found {found:?}"));
        }
    }
    assert!(
        wrong.is_empty(),
        "{} of {} points differ:\n{}",
        wrong.len(),
        points.len(),
        wrong[..wrong.len().min(40)].join("\n")
    );
    assert!(gaps > 0, "the gap is closed: remove GAP");
}

#[test]
fn a_range_inside_a_character_is_refused() {
    let document = Document::new(100, 100).unwrap();
    let node = document.create_text_node("é").unwrap();
    document.body().append_node(node.clone()).unwrap();
    assert!(node.range_client_rects(0..1).is_err());
    assert!(node.range_client_rects(0..3).is_err());
}
