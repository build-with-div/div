//! Children that come, go and move in boxes of every kind. This crate's
//! tests turn on `check-retained-layout`: each update lays the page out a
//! second time with nothing kept and compares every value of every fragment.

use div_dom::ElementTag;
use div_engine::{Engine, NodeHandle, ViewportMetrics};
use div_style::stylesheet::StyleSheet;

/// Styles of the box whose children change.
const BOXES: [&str; 20] = [
    "",
    "display: flow-root; width: 90px",
    "display: flex; flex-wrap: wrap; align-items: stretch",
    "display: flex; flex-direction: column; gap: 3px; height: 80px",
    "display: inline-flex; justify-content: space-between",
    "display: grid; grid-template-columns: 1fr auto 2fr; gap: 2px",
    "display: inline-grid; grid-auto-flow: column",
    "display: inline-block",
    "display: list-item; list-style-position: inside",
    "display: table",
    "display: table-row",
    "display: contents",
    "column-count: 2; column-gap: 4px",
    "height: 40px; overflow: auto",
    "writing-mode: vertical-rl; height: 90px",
    "direction: rtl; text-align: justify; width: 70px",
    "display: flex; flex-direction: row-reverse; align-items: baseline",
    "display: grid; grid-template-rows: masonry; align-items: center",
    "position: relative; padding: 3px; line-height: 2",
    "-webkit-line-clamp: 2; display: -webkit-box; -webkit-box-orient: vertical; overflow: hidden",
];

/// Styles of its children.
const CHILDREN: [&str; 16] = [
    "",
    "margin: 5px 0; height: 6px",
    "margin: -4px 0 9px",
    "float: left; width: 30px; height: 25px",
    "float: right; width: 20px; height: 12px; clear: right",
    "clear: both",
    "position: absolute; right: 2px; width: 9px; height: 9px",
    "position: sticky; top: 0",
    "display: inline",
    "display: inline-block; width: 20px; height: 1em",
    "display: list-item; list-style: decimal inside",
    "display: list-item; list-style: upper-roman outside; margin-left: 20px",
    "display: table-cell; padding: 2px; vertical-align: middle",
    "display: flex; flex: 1 1 10px",
    "display: none",
    "display: contents",
];

struct Random(u64);

impl Random {
    fn below(&mut self, end: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 % end as u64) as usize
    }
}

fn element(engine: &mut Engine, tag: ElementTag, class: &str) -> NodeHandle {
    let element = engine.create_native_element(tag).unwrap();
    engine.set_attribute(element, "class", class).unwrap();
    element
}

fn child(engine: &mut Engine, random: &mut Random) -> NodeHandle {
    if random.below(5) == 0 {
        return engine.create_text(" some text ").unwrap();
    }
    let tag = [ElementTag::Div, ElementTag::Span][random.below(2)];
    let class = format!("c{}", random.below(CHILDREN.len()));
    let child = element(engine, tag, &class);
    if random.below(4) > 0 {
        let text = ["one", "two words", "a longer line of words"][random.below(3)];
        let text = engine.create_text(text).unwrap();
        engine.append_child(child, text).unwrap();
    }
    child
}

#[test]
fn child_edits_lay_out_as_a_new_page() {
    let mut css = String::from("div, span { font-size: 10px }\n");
    for (index, style) in BOXES.iter().enumerate() {
        css += &format!(".b{index} {{ {style} }}\n");
    }
    for (index, style) in CHILDREN.iter().enumerate() {
        css += &format!(".c{index} {{ {style} }}\n");
    }
    let (sheet, _) = StyleSheet::from_css(&css);
    for tag in [ElementTag::Div, ElementTag::Fieldset] {
        for index in 0..BOXES.len() {
            let mut random = Random(0x9e37_79b9 + index as u64 * 7919);
            let viewport = ViewportMetrics::from_logical_size(160.0, 120.0, 1.0).unwrap();
            let mut engine = Engine::new(viewport).unwrap();
            engine.adopt_style_sheet(&sheet).unwrap();
            let root = engine.root();
            let around = element(&mut engine, ElementTag::Div, "");
            engine.append_child(root, around).unwrap();
            let parent = element(&mut engine, tag, &format!("b{index}"));
            engine.append_child(around, parent).unwrap();
            let mut children = Vec::new();
            for _ in 0..40 {
                match random.below(6) {
                    0 | 1 => {
                        let child = child(&mut engine, &mut random);
                        let place = random.below(children.len() + 1);
                        match children.get(place) {
                            Some(&next) => engine.insert_before(parent, child, next).unwrap(),
                            None => engine.append_child(parent, child).unwrap(),
                        }
                        children.insert(place, child);
                    }
                    2 if children.len() > 3 => {
                        let child = children.remove(random.below(children.len()));
                        engine.remove(child).unwrap();
                    }
                    3 if children.len() > 1 => {
                        let child = children.remove(random.below(children.len()));
                        engine.detach(child).unwrap();
                        engine.append_child(parent, child).unwrap();
                        children.push(child);
                    }
                    // Colors, and a background where none was.
                    4 | 5 if !children.is_empty() => {
                        let place = random.below(children.len() + 1);
                        let element = *children.get(place).unwrap_or(&parent);
                        let paint = ["", "background-color: red", "color: red; opacity: 0.5"];
                        let _ = engine.set_attribute(element, "style", paint[random.below(3)]);
                    }
                    _ => {}
                }
                engine.update().unwrap();
            }
        }
    }
}
