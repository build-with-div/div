//! Elements outside the document resolve their styles once, when something
//! reads them. The same edits with a read after each one, which resolves
//! them at every step, must give the same styles and boxes.

use div::prelude::*;
use div::{StylePreset, StyleSheet, TextNode};

const SHEET: &str = r#"
    :root { --gap: 3px }
    .a { color: rebeccapurple; font-size: 1.2em; padding: var(--gap) }
    .b > * { margin-left: 2px }
    .b :last-child { background-color: gold }
    div:has([role=note]) { border: 1px solid green }
    :has(> .c) + * { text-indent: 4px }
    :empty { min-height: 2px }
    .c ~ span { letter-spacing: 1px }
    span:nth-child(2n) { font-weight: 700 }
    td { padding-left: 5px }
    tr:last-child td { color: teal }
    [data-on] .a { font-style: italic }
    .d { width: 50%; display: flex }
    .d > span { color: inherit; --gap: 1em }
    .e::before { content: "e"; color: red }
"#;

const TAGS: [&str; 10] = [
    "div", "span", "p", "table", "tr", "td", "li", "button", "input", "h2",
];

/// A small generator, so a failure names the seed that repeats it.
struct Steps(u64);

impl Steps {
    fn below(&mut self, limit: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 >> 16) as usize % limit
    }
}

struct Page {
    document: Document,
    elements: Vec<Element>,
    texts: Vec<TextNode>,
    /// Whether to read a style after every edit.
    reads: bool,
}

impl Page {
    fn new(reads: bool) -> Self {
        let document = Document::new(400, 400).unwrap();
        document.set_style_preset(StylePreset::BROWSER).unwrap();
        document
            .adopt_stylesheet(&StyleSheet::parse(SHEET).unwrap())
            .unwrap();
        Self {
            document,
            elements: Vec::new(),
            texts: Vec::new(),
            reads,
        }
    }

    /// One edit. Whether it is allowed must not depend on the reads.
    fn edit(&mut self, steps: &mut Steps) -> bool {
        let count = self.elements.len();
        let kind = if count < 4 { 0 } else { steps.below(16) };
        let pick = |steps: &mut Steps| steps.below(count.max(1));
        let result = match kind {
            0 | 1 => {
                let tag = TAGS[steps.below(TAGS.len())];
                let element = Element::create(&self.document, tag).unwrap();
                self.elements.push(element);
                Ok(())
            }
            2..=4 => {
                let (parent, child) = (pick(steps), pick(steps));
                self.elements[parent].append_child(&self.elements[child])
            }
            5 => {
                let (parent, text) = (pick(steps), steps.below(3));
                self.elements[parent]
                    .create_text_child(["", "text", "more text"][text])
                    .map(|node| self.texts.push(node))
            }
            6 => match self.texts.len() {
                0 => Ok(()),
                texts => {
                    let text = steps.below(texts);
                    self.texts[text].set_data(["", "new"][steps.below(2)])
                }
            },
            7 | 8 => {
                let element = pick(steps);
                self.elements[element].set_class(["a", "b", "c d", "a e", ""][steps.below(5)])
            }
            9 => {
                let element = pick(steps);
                let (name, value) = [
                    ("role", "note"),
                    ("data-on", ""),
                    ("style", "color: blue; padding: 1em"),
                    ("bgcolor", "#ff0000"),
                    ("width", "40"),
                    ("lang", "de"),
                ][steps.below(6)];
                self.elements[element].set_attribute(name, value)
            }
            10 => {
                let element = pick(steps);
                let name = ["role", "data-on", "style", "class"][steps.below(4)];
                self.elements[element].remove_attribute(name).map(drop)
            }
            11 | 12 => {
                let element = pick(steps);
                let (name, value) = [
                    ("font-size", "150%"),
                    ("--gap", "7px"),
                    ("transform", "translateX(2em)"),
                    ("display", "inline-block"),
                    ("border", "2px solid currentColor"),
                    ("width", "calc(10px + 2em)"),
                ][steps.below(6)];
                self.elements[element].set_style(name, value)
            }
            13 => {
                let element = pick(steps);
                let property = [StyleProperty::FontSize, StyleProperty::Transform][steps.below(2)];
                self.elements[element].remove_property(property).map(drop)
            }
            14 => {
                let element = pick(steps);
                self.elements[element].detach()
            }
            _ => {
                let element = pick(steps);
                self.document.body().append_child(&self.elements[element])
            }
        };
        if self.reads {
            for element in &self.elements {
                element.computed_style().unwrap();
            }
        }
        result.is_ok()
    }

    fn styles(&self) -> Vec<String> {
        let styles = self.elements.iter().map(Element::computed_style);
        styles
            .map(|style| format!("{:?}", style.unwrap()))
            .collect()
    }

    fn boxes(&self) -> Vec<String> {
        let boxes = self.elements.iter().map(Element::bounding_rect);
        boxes.map(|rect| format!("{rect:?}")).collect()
    }
}

#[test]
fn styles_that_waited_equal_styles_resolved_at_every_edit() {
    for seed in 1..=60 {
        let (mut waits, mut reads) = (Page::new(false), Page::new(true));
        let (mut one, mut other) = (Steps(seed * 7919), Steps(seed * 7919));
        for step in 0..60 {
            let allowed = waits.edit(&mut one);
            assert_eq!(allowed, reads.edit(&mut other), "seed {seed}, step {step}");
        }
        for (index, (waited, read)) in waits.styles().iter().zip(reads.styles()).enumerate() {
            assert_eq!(*waited, read, "seed {seed}, element {index}");
        }
        assert_eq!(waits.boxes(), reads.boxes(), "seed {seed}");
    }
}

#[test]
fn a_detached_element_answers_for_every_edit() {
    let document = Document::new(200, 200).unwrap();
    let parent = Element::create(&document, "div").unwrap();
    let child = Element::create(&document, "span").unwrap();
    parent.append_child(&child).unwrap();
    parent.set_style("font-size", "20px").unwrap();
    child.set_style("width", "2em").unwrap();
    assert_eq!(child.computed_style().unwrap().font_size, 20.0);
    parent.set_style("font-size", "30px").unwrap();
    assert_eq!(child.computed_style().unwrap().font_size, 30.0);
    child.detach().unwrap();
    assert_eq!(child.computed_style().unwrap().font_size, 16.0);
}

#[test]
fn a_bad_value_on_a_detached_element_is_an_error_at_once() {
    let document = Document::new(200, 200).unwrap();
    let element = Element::create(&document, "div").unwrap();
    element.set_style("width", "10px").unwrap();
    assert!(element.set_style("width", "ten").is_err());
    document.body().append_child(&element).unwrap();
    assert_eq!(element.bounding_rect().unwrap().unwrap().width, 10.0);
}
