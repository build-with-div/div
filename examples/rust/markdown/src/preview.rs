//! The preview: Div's elements, changed only where the text's views changed,
//! so that typing does not make the whole page again.

use std::cell::RefCell;

use div::prelude::*;
use div::Node;

use crate::view::{View, ViewElement};

pub struct Preview {
    document: Document,
    root: Element,
    shown: RefCell<Vec<View>>,
}

impl Preview {
    pub fn new(document: Document, root: Element) -> Self {
        Self {
            document,
            root,
            shown: RefCell::default(),
        }
    }

    pub fn show(&self, views: Vec<View>) -> Result<(), Error> {
        let old = self.shown.take();
        self.patch_children(&self.root, &old, &views)?;
        *self.shown.borrow_mut() = views;
        Ok(())
    }

    /// Makes every element again, for a text from another folder: the same
    /// address can name another picture there.
    pub fn show_again(&self, views: Vec<View>) -> Result<(), Error> {
        self.patch_children(&self.root, &self.shown.take(), &[])?;
        self.show(views)
    }

    /// How far down the page `line` of the source is, `line` with a fraction.
    pub fn offset_of_line(&self, line: f64) -> Result<f64, Error> {
        let nodes = self.root.child_nodes()?;
        let Some(origin) = self.root.bounding_rect()? else {
            return Ok(0.0);
        };
        // The last known pair of line and offset before `line`.
        let mut before = (0.0, 0.0);
        for (view, node) in self.shown.borrow().iter().zip(&nodes) {
            let (View::Element(view), Some(element)) = (view, node.as_element()) else {
                continue;
            };
            let Some(rect) = element.bounding_rect()?.filter(|_| !view.lines.is_empty()) else {
                continue;
            };
            let top = f64::from(rect.y - origin.y);
            for point in [
                (view.lines.start as f64, top),
                (view.lines.end as f64, top + f64::from(rect.height)),
            ] {
                if point.0 > line {
                    let part = (line - before.0) / (point.0 - before.0);
                    return Ok(before.1 + (point.1 - before.1) * part);
                }
                before = point;
            }
        }
        Ok(before.1)
    }

    /// Makes `parent`, which shows `old`, show `new`.
    fn patch_children(&self, parent: &Element, old: &[View], new: &[View]) -> Result<(), Error> {
        let shorter = old.len().min(new.len());
        let start = (0..shorter)
            .take_while(|&index| old[index] == new[index])
            .count();
        let end = (0..shorter - start)
            .take_while(|&index| old[old.len() - 1 - index] == new[new.len() - 1 - index])
            .count();
        let (old_end, new_end) = (old.len() - end, new.len() - end);
        if start == old_end && start == new_end {
            return Ok(());
        }
        let nodes = parent.child_nodes()?;
        let after = nodes.get(old_end);
        let both = start + (old_end - start).min(new_end - start);
        for index in start..both {
            self.patch(parent, &nodes[index], &old[index], &new[index])?;
        }
        for node in &nodes[both..old_end] {
            node.clone().remove()?;
        }
        for view in &new[both..new_end] {
            parent.insert_node_before(self.make(view)?, after)?;
        }
        Ok(())
    }

    fn patch(&self, parent: &Element, node: &Node, old: &View, new: &View) -> Result<(), Error> {
        match (old, new) {
            (View::Text(old), View::Text(new)) => match node.as_text() {
                Some(text) if old != new => text.set_data(new),
                _ => Ok(()),
            },
            (View::Element(old), View::Element(new)) if old.tag == new.tag => {
                let Some(element) = node.as_element() else {
                    return Ok(());
                };
                patch_attributes(element, old, new)?;
                self.patch_children(element, &old.children, &new.children)
            }
            _ => {
                parent.replace_child(self.make(new)?, node)?;
                node.clone().remove()
            }
        }
    }

    fn make(&self, view: &View) -> Result<Node, Error> {
        let view = match view {
            View::Text(text) => return Ok(self.document.create_text_node(text)?.into()),
            View::Element(view) => view,
        };
        let element = Element::create(&self.document, view.tag)?;
        for (name, value) in &view.attributes {
            element.set_attribute(name, value)?;
        }
        for child in &view.children {
            element.append_node(self.make(child)?)?;
        }
        Ok(element.into())
    }
}

fn patch_attributes(element: &Element, old: &ViewElement, new: &ViewElement) -> Result<(), Error> {
    if old.attributes == new.attributes {
        return Ok(());
    }
    for (name, _) in &old.attributes {
        if new.attribute(name).is_none() {
            element.remove_attribute(name)?;
        }
    }
    for (name, value) in &new.attributes {
        if old.attribute(name) != Some(value) {
            element.set_attribute(name, value)?;
        }
    }
    if new.tag == "input" {
        // A click may have changed the box already.
        element.set_checked(new.attribute("checked").is_some())?;
    }
    Ok(())
}
