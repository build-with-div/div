//! An edit of children restyles the siblings whose match it can change and no
//! other. Every tree that edits lead to is compared with the same tree made
//! at once, for each kind of selector that reads a place among siblings
//! (Selectors 4, sections 13 and 15).

use div_dom::ElementTag;
use div_engine::{Engine, NodeHandle, ViewportMetrics};
use div_style::stylesheet::StyleSheet;

const SELECTORS: &[&str] = &[
    ".a:first-child",
    ".a:last-child",
    "span:only-child",
    ".b:not(:last-child)",
    ".a:nth-child(odd)",
    ".b:nth-child(3n + 1)",
    "div:nth-last-child(2)",
    "span:first-of-type",
    "div:last-of-type",
    "span:only-of-type",
    ".a + .b",
    ".a + .b + span",
    ".c ~ .a",
    ".c ~ div ~ .b",
    ".c + .a ~ .b",
    ".a:first-child + .b",
    ".b:last-child ~ span",
    "span:nth-child(2) ~ .c",
    ".a:first-child legend",
    ".c ~ .a legend",
    ".b + .a > legend",
    "div:nth-child(even) legend",
    ":nth-child(2 of .a)",
    ":nth-last-child(2 of .b)",
    ":nth-child(2 of .a + .b)",
    ":is(.a, .b):first-child",
    ".c:not(.a ~ .c)",
    ":is(.a + .b) ~ span legend",
    ":is(form:first-child .a) + .b",
    "form:last-child > .a",
    "form + form > .b",
    "form:empty + form",
    "form:empty",
    "form:empty ~ form > .a",
    "form:has(> .c) + form",
    "form:has(.a + .b) > span",
    "form:has(.b) > .a",
    "form:has(> .b)",
    ".a:has(legend) + .b",
    "span:not(:has(.x))",
    "form:not(:has(> .c)) div",
    "form:has(.a:not(.b .c))",
    "form:has(.b.c):last-child legend",
    "form:has(> .a .x)",
    "form:has(> .a + .b > .x)",
    "form:has(+ form .x)",
    "form:has(~ form > .a > .x) > .b",
    ".a:has(+ .b .x)",
    ".a:has(~ .b + .a > .x) legend",
    ".a:has(> .x) > .x",
    ".x",
    ".b .x",
    ".a:not(:has(.x)) ~ .b",
    "* + *",
    ":first-child > legend",
];

/// A random number below `below`, from a fixed sequence.
struct Random(u64);

impl Random {
    fn below(&mut self, below: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 >> 16) as usize % below
    }
}

struct Page {
    engine: Engine,
    parents: Vec<NodeHandle>,
}

/// An element's name, its classes and those of the element in it.
type Kind = (ElementTag, &'static str, &'static str);

const KINDS: [Kind; 8] = [
    (ElementTag::Span, "a", ""),
    (ElementTag::Span, "b", ""),
    (ElementTag::Span, "a c", ""),
    (ElementTag::Div, "a", ""),
    (ElementTag::Div, "b c", ""),
    (ElementTag::Div, "", ""),
    (ElementTag::Span, "b", "x"),
    (ElementTag::Div, "a", "x"),
];

impl Page {
    fn new(css: &str) -> Self {
        let viewport = ViewportMetrics::from_logical_size(320.0, 200.0, 1.0).unwrap();
        let mut engine = Engine::new(viewport).unwrap();
        let (sheet, report) = StyleSheet::from_css(css);
        assert!(report.is_empty(), "{report}");
        engine.adopt_style_sheet(&sheet).unwrap();
        let main = engine.create_element(ElementTag::Div).unwrap();
        engine.append_child(engine.root(), main).unwrap();
        let parents = (0..3)
            .map(|_| {
                let parent = engine.create_element(ElementTag::Form).unwrap();
                engine.append_child(main, parent).unwrap();
                parent
            })
            .collect();
        Self { engine, parents }
    }

    fn element(&mut self, (tag, class, inner_class): Kind) -> NodeHandle {
        let element = self.engine.create_element(tag).unwrap();
        self.engine.set_attribute(element, "class", class).unwrap();
        let inner = self.engine.create_element(ElementTag::Legend).unwrap();
        self.engine
            .set_attribute(inner, "class", inner_class)
            .unwrap();
        self.engine.append_child(element, inner).unwrap();
        element
    }

    fn children(&self, parent: usize) -> Vec<NodeHandle> {
        self.engine.child_nodes(self.parents[parent]).unwrap()
    }

    /// The `z-index` of each parent, element and inner element, in order.
    fn styles(&self) -> Vec<Option<i32>> {
        let mut nodes = Vec::new();
        for parent in 0..self.parents.len() {
            nodes.push(self.parents[parent]);
            for child in self.children(parent) {
                nodes.push(child);
                nodes.extend(self.engine.first_child(child).unwrap());
            }
        }
        nodes
            .into_iter()
            .map(|node| self.engine.computed_style(node).unwrap().z_index)
            .collect()
    }
}

fn edits(css: &str, seed: u64) {
    let mut random = Random(seed | 1);
    let mut page = Page::new(css);
    let mut trees: Vec<Vec<(NodeHandle, Kind)>> = vec![Vec::new(); 3];
    for step in 0..40 {
        let to = random.below(3);
        let from = random.below(3);
        match random.below(8) {
            0 | 1 => {
                let kind = KINDS[random.below(KINDS.len())];
                let element = page.element(kind);
                let place = random.below(trees[to].len() + 1);
                let before = trees[to].get(place).map(|(node, _)| *node);
                match before {
                    Some(before) => page
                        .engine
                        .insert_before(page.parents[to], element, before)
                        .unwrap(),
                    None => page.engine.append_child(page.parents[to], element).unwrap(),
                }
                trees[to].insert(place, (element, kind));
            }
            2 if !trees[from].is_empty() => {
                let place = random.below(trees[from].len());
                let (element, _) = trees[from].remove(place);
                if random.below(2) == 0 {
                    page.engine.remove(element).unwrap();
                } else {
                    page.engine.detach(element).unwrap();
                }
            }
            3 if !trees[from].is_empty() => {
                let place = random.below(trees[from].len());
                let moved = trees[from].remove(place);
                let place = random.below(trees[to].len() + 1);
                let before = trees[to].get(place).map(|(node, _)| *node);
                page.engine
                    .move_before(page.parents[to], moved.0, before)
                    .unwrap();
                trees[to].insert(place, moved);
            }
            // Several edits, restyled once.
            4 => {
                let mut order = trees[to].clone();
                for _ in 0..random.below(3) {
                    let kind = KINDS[random.below(KINDS.len())];
                    order.push((page.element(kind), kind));
                }
                for index in (1..order.len()).rev() {
                    order.swap(index, random.below(index + 1));
                }
                let mut places = Vec::new();
                for index in (0..order.len()).rev() {
                    let next = order.get(index + 1).map(|(node, _)| *node);
                    places.push((order[index].0, next));
                }
                page.engine
                    .place_children(page.parents[to], &places)
                    .unwrap();
                trees[to] = order;
            }
            // Other classes, and other siblings match through them.
            6 | 7 if !trees[from].is_empty() => {
                let place = random.below(trees[from].len());
                let (element, (tag, ..)) = trees[from][place];
                let (_, class, inner_class) = KINDS[random.below(KINDS.len())];
                page.engine.set_attribute(element, "class", class).unwrap();
                let inner = page.engine.first_child(element).unwrap().unwrap();
                page.engine
                    .set_attribute(inner, "class", inner_class)
                    .unwrap();
                trees[from][place].1 = (tag, class, inner_class);
            }
            5 if trees[from].len() > 2 => {
                let first = random.below(trees[from].len() - 1);
                let gone: Vec<_> = trees[from].drain(first..first + 2).collect();
                let gone: Vec<_> = gone.into_iter().map(|(node, _)| node).collect();
                page.engine.remove_nodes(&gone).unwrap();
            }
            _ => continue,
        }
        let mut fresh = Page::new(css);
        for (parent, tree) in trees.iter().enumerate() {
            for (_, kind) in tree {
                let element = fresh.element(*kind);
                fresh
                    .engine
                    .append_child(fresh.parents[parent], element)
                    .unwrap();
            }
        }
        // All of it once more, from the sheet alone.
        fresh
            .engine
            .adopt_style_sheet(&StyleSheet::from_css("").0)
            .unwrap();
        assert_eq!(
            page.styles(),
            fresh.styles(),
            "{css}, seed {seed}, step {step}"
        );
    }
}

#[test]
fn edited_trees_have_the_styles_of_new_ones() {
    for (index, selector) in SELECTORS.iter().enumerate() {
        for seed in 0..2 {
            edits(
                &format!("{selector} {{ z-index: 1 }}"),
                (index as u64 + 1).wrapping_mul(0x9e37_79b9_7f4a_7c15) ^ (seed * 0x1234_5678_9abc),
            );
        }
    }
}

#[test]
fn edited_trees_have_the_styles_of_new_ones_with_many_rules() {
    let css: String = SELECTORS
        .iter()
        .enumerate()
        .map(|(index, selector)| format!("{selector} {{ z-index: {index} }}\n"))
        .collect();
    for seed in 0..12 {
        edits(&css, seed * 0x9e37_79b9 + 77);
    }
}

/// How many elements an edit of a list of 100 rows restyles.
fn restyled(css: &str, edit: impl FnOnce(&mut Page, &[NodeHandle])) -> usize {
    let mut page = Page::new(css);
    let rows: Vec<_> = (0..100).map(|_| page.element(KINDS[0])).collect();
    for row in &rows {
        page.engine.append_child(page.parents[0], *row).unwrap();
    }
    page.engine.update().unwrap();
    page.engine.record_selector_restyles();
    edit(&mut page, &rows);
    page.engine.take_selector_restyles().len()
}

#[test]
fn a_new_last_row_restyles_the_row_before_it_at_most() {
    let append = |page: &mut Page, _: &[NodeHandle]| {
        let row = page.element(KINDS[0]);
        page.engine.take_selector_restyles();
        page.engine.record_selector_restyles();
        page.engine.append_child(page.parents[0], row).unwrap();
    };
    // The row and what is in it, and the one before with `:last-child`.
    for (css, expected) in [
        ("span:nth-child(odd) { z-index: 1 }", 2),
        ("span + span { z-index: 1 }", 2),
        (".c ~ span { z-index: 1 }", 2),
        ("span:last-child { z-index: 1 }", 4),
        ("div:nth-last-child(2) { z-index: 1 }", 2),
    ] {
        assert_eq!(restyled(css, append), expected, "{css}");
    }
    let prepend = |page: &mut Page, rows: &[NodeHandle]| {
        let row = page.element(KINDS[0]);
        page.engine.take_selector_restyles();
        page.engine.record_selector_restyles();
        page.engine
            .insert_before(page.parents[0], row, rows[0])
            .unwrap();
    };
    assert_eq!(restyled("span:first-child { z-index: 1 }", prepend), 4);
    assert_eq!(restyled("span + span { z-index: 1 }", prepend), 4);
}

/// A control that was disabled before it came to its place did not change
/// there, so no later update restyles all of its siblings.
#[test]
fn a_new_disabled_control_restyles_no_siblings_before_it() {
    let append = |page: &mut Page, rows: &[NodeHandle]| {
        // The new element may get the place in memory of a removed one.
        page.engine.remove(rows[50]).unwrap();
        page.engine.update().unwrap();
        let button = page.engine.create_element(ElementTag::Button).unwrap();
        page.engine.set_attribute(button, "class", "a").unwrap();
        page.engine.set_attribute(button, "disabled", "").unwrap();
        page.engine.set_attribute(button, "class", "b").unwrap();
        page.engine.take_selector_restyles();
        page.engine.record_selector_restyles();
        page.engine.append_child(page.parents[0], button).unwrap();
        page.engine.update().unwrap();
    };
    let css = ".b { z-index: 2 } button:disabled ~ span { z-index: 1 }";
    assert_eq!(restyled(css, append), 1);
}

/// `:has(:disabled)` (Selectors 4, sections 4.5 and 11.4) sees the state
/// though a style write resolved the control before the update.
#[test]
fn a_has_rule_sees_a_state_that_a_style_write_resolved() {
    let mut page = Page::new("form:has(:disabled) { z-index: 1 }");
    let button = page.engine.create_element(ElementTag::Button).unwrap();
    let form = page.parents[0];
    page.engine.append_child(form, button).unwrap();
    page.engine.update().unwrap();
    assert_eq!(page.engine.computed_style(form).unwrap().z_index, None);
    page.engine.set_attribute(button, "disabled", "").unwrap();
    page.engine
        .set_attribute(button, "style", "opacity: 0.3")
        .unwrap();
    page.engine.update().unwrap();
    assert_eq!(page.engine.computed_style(form).unwrap().z_index, Some(1));
}
