//! Selectors that read children and siblings stay right as children come and
//! go: after each edit every element has the style it has in a document that
//! starts with that tree and restyles whole.

use div::prelude::*;
use div::{StylePreset, StyleSheet};

/// Each sheet marks what it matches with `order`, which nothing else sets.
const SHEETS: [&str; 14] = [
    "details:has(> summary) { order: 1 }",
    "details:not(:has(p)) b { order: 1 }",
    "details:has(> p + b) { order: 1 }",
    "details:has(~ p) { order: 1 }",
    ":has(> summary) { order: 1 }",
    "summary ~ summary { order: 1 }",
    "p + b { order: 1 }",
    "p + * b { order: 1 }",
    "b:first-child { order: 1 }",
    "p:last-child > * { order: 1 }",
    "b:nth-child(2 of .on) { order: 1 }",
    ":not(p:only-child) { order: 1 }",
    "p:empty + b { order: 1 }",
    "div > :is(p:nth-of-type(2), b:last-of-type) { order: 1 }",
];
const TAGS: [&str; 5] = ["div", "details", "p", "summary", "b"];

/// A tree as each node's parent, place and tag, in an order that builds it.
type Tree = Vec<Option<(usize, usize)>>;

struct Page {
    document: Document,
    nodes: Vec<Element>,
}

fn page(sheet: &'static str, count: usize) -> Page {
    let document = Document::new(400, 400).unwrap();
    document.set_style_preset(StylePreset::BROWSER).unwrap();
    document
        .adopt_stylesheet(&StyleSheet::parse(sheet).unwrap())
        .unwrap();
    let nodes = (0..count).map(|i| element(&document, i)).collect();
    Page { document, nodes }
}

fn element(document: &Document, i: usize) -> Element {
    let node = Element::create(document, TAGS[i % TAGS.len()]).unwrap();
    if i % 3 != 0 {
        node.set_attribute("class", "on").unwrap();
    }
    node
}

fn child_elements(parent: &Element) -> Vec<Element> {
    let mut children = Vec::new();
    let mut child = parent.first_child().unwrap();
    while let Some(element) = child {
        child = element.next_sibling().unwrap();
        children.push(element);
    }
    children
}

impl Page {
    /// Put a node in its parent, the root for `usize::MAX`, before the child
    /// at `place` or last.
    fn place(&self, node: usize, parent: usize, place: usize) {
        let parent = match parent {
            usize::MAX => self.document.body(),
            parent => self.nodes[parent].clone(),
        };
        let children = child_elements(&parent);
        let others: Vec<&Element> = children
            .iter()
            .filter(|child| !child.is_same_node(&self.nodes[node]).unwrap())
            .collect();
        match others.get(place) {
            Some(before) => parent.insert_before(&self.nodes[node], before).unwrap(),
            None => parent.append_child(&self.nodes[node]).unwrap(),
        }
    }

    /// Remove a node with what is in it. New elements take their numbers.
    fn remove(&mut self, node: usize) {
        let tree = self.tree();
        self.nodes[node].remove().unwrap();
        for i in 0..self.nodes.len() {
            let mut above = Some(i);
            while let Some(at) = above.filter(|at| *at != node && *at != usize::MAX) {
                above = tree[at].map(|(parent, _)| parent);
            }
            if above == Some(node) {
                self.nodes[i] = element(&self.document, i);
            }
        }
    }

    fn matched(&self, placed: &Tree) -> Vec<bool> {
        self.nodes
            .iter()
            .zip(placed)
            .map(|(node, placed)| {
                placed.is_some() && node.computed_style().unwrap().order == 1
            })
            .collect()
    }

    /// Where each node is now: its parent and its place.
    fn tree(&self) -> Tree {
        let mut tree = vec![None; self.nodes.len()];
        let mut open = vec![(usize::MAX, self.document.body())];
        while let Some((index, parent)) = open.pop() {
            for (place, child) in child_elements(&parent).into_iter().enumerate() {
                let node = self
                    .nodes
                    .iter()
                    .position(|node| node.is_same_node(&child).unwrap())
                    .unwrap();
                tree[node] = Some((index, place));
                open.push((node, child));
            }
        }
        tree
    }
}

/// The same tree, built before its style sheet comes.
fn rebuilt(sheet: &'static str, tree: &Tree) -> Vec<bool> {
    let page = page("p { order: 0 }", tree.len());
    let mut open = vec![usize::MAX];
    while let Some(parent) = open.pop() {
        let mut children: Vec<(usize, usize)> = tree
            .iter()
            .enumerate()
            .filter_map(|(node, at)| at.filter(|at| at.0 == parent).map(|at| (at.1, node)))
            .collect();
        children.sort_unstable();
        for (_, node) in children {
            page.place(node, parent, usize::MAX);
            open.push(node);
        }
    }
    page.document
        .adopt_stylesheet(&StyleSheet::parse(sheet).unwrap())
        .unwrap();
    page.matched(tree)
}

#[test]
fn styles_after_child_edits_equal_a_fresh_documents() {
    for (seed, sheet) in SHEETS.into_iter().enumerate() {
        let mut page = page(sheet, 15);
        let mut state = seed as u32 + 1;
        let mut next = |below: usize| {
            state = state.wrapping_mul(1_103_515_245).wrapping_add(12_345);
            (state >> 16) as usize % below
        };
        let mut matches = 0;
        for step in 0..80 {
            let node = next(15);
            let tree = page.tree();
            if next(4) == 0 && tree[node].is_some() {
                page.remove(node);
            } else {
                // An earlier node holds a later one, so no node is in itself.
                let parent = match next(node + 1) {
                    0 => usize::MAX,
                    parent if tree[parent - 1].is_none() => usize::MAX,
                    parent => parent - 1,
                };
                page.place(node, parent, next(4));
            }
            let tree = page.tree();
            let found = page.matched(&tree);
            let expected = rebuilt(sheet, &tree);
            assert_eq!(found, expected, "{sheet} step {step}: {tree:?}");
            matches += found.iter().filter(|matched| **matched).count();
        }
        assert!(matches > 0, "{sheet} matched nothing");
    }
}
