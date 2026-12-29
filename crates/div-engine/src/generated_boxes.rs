//! The pseudo-elements of style rules (CSS Pseudo-Elements 4).
//!
//! `::before` and `::after` are nodes of the retained tree, inside their
//! element and beside its content: they take part in the cascade, in
//! transitions and in layout as elements do. A node is there while some rule
//! matches; without `content` it has no box. `::marker`, `::placeholder`,
//! `::first-line` and `::first-letter` are styles their element carries.

use std::collections::{HashMap, HashSet};

use div_style::selector::PseudoElement;

use super::*;
use div_style::Declaration;

/// The boxes style rules made, and what to look at before the next layout.
#[derive(Debug, Default)]
pub(crate) struct GeneratedBoxes {
    /// Each `::before` or `::after` node, with the Text node of its content.
    texts: HashMap<NodeId, Option<NodeId>>,
    /// Whether a list item's marker may have `content`.
    markers: bool,
    /// The nodes whose style was resolved since the last look.
    stale: HashSet<NodeId>,
    /// Whether the tree changed, which can move counters and quotes.
    moved: bool,
}

impl GeneratedBoxes {
    /// How many entries it holds, for tests that look for leaks.
    pub(crate) fn retained(&self) -> usize {
        self.texts.len() + self.stale.len()
    }

    /// Forget a node that is released.
    pub(crate) fn forget(&mut self, node: NodeId) {
        self.texts.remove(&node);
        self.stale.remove(&node);
        self.moved = true;
    }

    /// Write every counter again.
    pub(crate) fn renumber(&mut self) {
        self.moved = true;
    }
}

const BOXES: [(PseudoElement, PseudoElementKind); 2] = [
    (PseudoElement::Before, PseudoElementKind::Before),
    (PseudoElement::After, PseudoElementKind::After),
];

/// The pseudo-elements an element carries, as [`PseudoStyleTarget`] counts.
pub(crate) const CARRIED: [PseudoElement; 4] = [
    PseudoElement::FirstLine,
    PseudoElement::FirstLetter,
    PseudoElement::Marker,
    PseudoElement::Placeholder,
];

impl Engine {
    /// The element and the pseudo-element whose rules style `node`, for a
    /// box a rule made.
    pub(crate) fn generated_box(&self, node: NodeId) -> Option<(NodeId, PseudoElement)> {
        let data = self.document.node(node);
        let kind = data.pseudo_kind?;
        let (pseudo, _) = BOXES.iter().find(|(_, known)| *known == kind)?;
        self.generated
            .texts
            .contains_key(&node)
            .then_some((data.pseudo_origin, *pseudo))
    }

    /// The element a press on `node` belongs to: the originating element for
    /// a generated box and for its text.
    pub(crate) fn authored_owner(&self, node: NodeId) -> NodeId {
        let mut owner = node;
        while !owner.is_none() {
            if let Some((origin, _)) = self.generated_box(owner) {
                return origin;
            }
            if self.document.node(owner).tag != ElementTag::Text {
                break;
            }
            owner = self.document.node(owner).parent;
        }
        node
    }

    /// Whether a rule may give `node` a box, or has. A change of such rules
    /// shows in no computed value of the element itself.
    pub(crate) fn has_box_rules(&self, node: NodeId) -> Result<bool, EngineError> {
        for (pseudo, kind) in BOXES {
            if self.box_of(node, kind).is_some() || self.wants_box(node, pseudo)? {
                return Ok(true);
            }
        }
        Ok(false)
    }

    fn box_of(&self, node: NodeId, kind: PseudoElementKind) -> Option<NodeId> {
        if self.generated.texts.is_empty() {
            return None;
        }
        self.document
            .children(node)
            .find(|child| self.document.node(*child).pseudo_kind == Some(kind))
            .filter(|child| self.generated.texts.contains_key(child))
    }

    fn wants_box(&self, node: NodeId, pseudo: PseudoElement) -> Result<bool, EngineError> {
        if !self.rule_set.styles_pseudo_element(pseudo) || !takes_boxes(self.document.node(node)) {
            return Ok(false);
        }
        let Some(&index) = self.node_slots.get(&node) else {
            return Ok(false);
        };
        self.matches_pseudo_element(self.handle_for_slot(index), pseudo)
    }

    /// Note that `node`'s style was resolved.
    pub(crate) fn note_generated_boxes(&mut self, node: NodeId) {
        self.generated.markers |= self.document.node(node).style.marker_content().is_some();
        if self.rule_set.styles_pseudo_element(PseudoElement::Before)
            || self.rule_set.styles_pseudo_element(PseudoElement::After)
            || self.generated.markers
            || !self.generated.texts.is_empty()
        {
            self.generated.stale.insert(node);
        }
    }

    /// Note that an attribute of `node` changed: `attr()` may read it.
    /// So may the marker of a list item, which has no box of its own, and
    /// its number comes from attributes.
    pub(crate) fn note_generated_attribute(&mut self, node: NodeId, name: &str) {
        let data = self.document.node(node);
        let is_marked = matches!(data.local_name(), Some("ol" | "li"))
            || data.style.display == Display::ListItem;
        let numbers = ["value", "start", "reversed", "type"]
            .iter()
            .any(|number| name.eq_ignore_ascii_case(number));
        if is_marked && numbers {
            self.mark_dirty(InvalidationClass::Subtree);
            self.generated.stale.insert(node);
        } else if data.style.marker_content().is_some() {
            self.generated.stale.insert(node);
        }
        for (_, kind) in BOXES {
            if let Some(child) = self.box_of(node, kind) {
                self.generated.stale.insert(child);
            }
        }
    }

    /// A generated box without `content` is not made (CSS Content 3,
    /// section 2).
    pub(crate) fn hide_box_without_content(&self, node: NodeId, style: &mut ComputedStyle) {
        if self.generated_box(node).is_some()
            && style.content.as_ref().is_none_or(Vec::is_empty)
            && style.display != Display::None
        {
            style.update_derived(|fields| {
                fields.display = Display::None;
                fields.original_display = None;
            });
        }
    }

    /// Make, remove and fill the boxes of `::before` and `::after`, and write
    /// the markers whose `::marker` has `content`.
    pub(crate) fn sync_generated_boxes(&mut self) -> Result<(), EngineError> {
        if self.generated.stale.is_empty() && !self.generated.moved {
            return Ok(());
        }
        let stale = std::mem::take(&mut self.generated.stale);
        let mut changed = false;
        for &node in &stale {
            if !self.node_slots.contains_key(&node) {
                continue;
            }
            for (pseudo, kind) in BOXES {
                match (self.box_of(node, kind), self.wants_box(node, pseudo)?) {
                    (None, true) => {
                        let made = self.document.insert_pseudo_element(node, kind);
                        self.generated.texts.insert(made, None);
                        self.register_native_node(made);
                        self.refresh_inherited_styles(made)?;
                        changed = true;
                    }
                    (Some(old), false) => {
                        let index = self.node_slots[&old];
                        self.remove(self.handle_for_slot(index))?;
                        self.generated.forget(old);
                        changed = true;
                    }
                    _ => {}
                }
            }
        }
        // The boxes just made are resolved too; they have none of their own.
        self.generated.stale.clear();
        if changed {
            self.mark_dirty(InvalidationClass::Subtree);
        }
        self.generated.moved = false;
        self.fill_generated_boxes()
    }

    fn fill_generated_boxes(&mut self) -> Result<(), EngineError> {
        if self.generated.texts.is_empty() && !self.generated.markers {
            return Ok(());
        }
        let mut markers = HashMap::new();
        for (node, generated) in self.document.generated_texts() {
            if self.document.node(node).pseudo_kind.is_none() {
                markers.insert(node, generated);
                continue;
            }
            let Some(&text) = self.generated.texts.get(&node) else {
                continue;
            };
            match text {
                Some(text) => {
                    let handle = self.handle_for_slot(self.node_slots[&text]);
                    self.set_text(handle, generated)?;
                }
                None if generated.is_empty() => {}
                None => {
                    let text = self.document.append_generated_text(node, generated);
                    self.register_native_node(text);
                    self.generated.texts.insert(node, Some(text));
                    self.refresh_inherited_styles(text)?;
                    self.mark_dirty(InvalidationClass::Subtree);
                }
            }
        }
        if self.generated.markers {
            self.write_markers(markers);
        }
        self.generated.stale.clear();
        Ok(())
    }

    /// Give each list item the text of its marker's `content`, and take it
    /// from those that show their number or bullet again.
    fn write_markers(&mut self, mut markers: HashMap<NodeId, String>) {
        let mut changed = false;
        let nodes: Vec<NodeId> = self.node_slots.keys().copied().collect();
        for node in nodes {
            changed |= self.document.set_marker(node, markers.remove(&node));
        }
        if changed {
            self.mark_dirty(InvalidationClass::Subtree);
        }
    }

    /// The declarations for the pseudo-element an element carries: those of
    /// rules, and between the normal and the important ones `declared`, which
    /// were set on the element. `None` without either.
    pub(crate) fn carried_pseudo_declarations(
        &self,
        index: u32,
        target: usize,
        declared: Option<&Style>,
    ) -> Result<Option<AuthoredStyleDeclarations>, EngineError> {
        let pseudo = CARRIED[target];
        let declared = declared.map(Self::canonical_declarations).transpose()?;
        if !self.rule_set.styles_pseudo_element(pseudo) {
            return Ok(declared);
        }
        // The user agent's colour of a placeholder, below every rule.
        let base = if pseudo == PseudoElement::Placeholder {
            let grey = Declaration {
                property: StyleProperty::Color,
                value: StyleValue::Color(Color::from_rgba8(117, 117, 117, 255)),
            };
            Self::canonical_declarations(&std::iter::once(grey).collect())?
        } else {
            AuthoredStyleDeclarations::default()
        };
        let handle = self.handle_for_slot(index);
        let folded = self.pseudo_element_declarations(handle, pseudo, base, declared.as_ref())?;
        Ok(folded.or(declared))
    }
}

/// Whether an element has room for `::before` and `::after`: its content is
/// neither replaced nor a control's own.
fn takes_boxes(data: &div_dom::NodeData) -> bool {
    data.pseudo_kind.is_none()
        && data.namespace == div_dom::Namespace::Html
        && !matches!(
            data.tag,
            ElementTag::Text
                | ElementTag::Break
                | ElementTag::WordBreak
                | ElementTag::Image
                | ElementTag::Canvas
                | ElementTag::Svg
                | ElementTag::IFrame
                | ElementTag::Object
                | ElementTag::Audio
                | ElementTag::Video
                | ElementTag::Embed
                | ElementTag::Input
                | ElementTag::TextArea
                | ElementTag::Select
                | ElementTag::Meter
                | ElementTag::Progress
                | ElementTag::Viewport
        )
}
