//! The pseudo-elements of style rules (CSS Pseudo-Elements 4).
//!
//! `::before` and `::after` are nodes of the retained tree, inside their
//! element and beside its content: they take part in the cascade, in
//! transitions and in layout as elements do. A node is there while some rule
//! matches; without `content` it has no box. `::marker`, `::placeholder`,
//! `::first-line` and `::first-letter` are styles their element carries.

use std::collections::{HashMap, HashSet};

use div_dom::{GeneratedPiece, MarkerContent, MarkerPiece, ReplacedContent, ReplacedResourceKind};
use div_style::selector::PseudoElement;

use super::*;
use div_style::{CssImage, Declaration, ImageResourceId};

/// The boxes style rules made, and what to look at before the next layout.
#[derive(Debug, Default)]
pub(crate) struct GeneratedBoxes {
    /// Each `::before` or `::after` node, with the nodes of its content.
    boxes: HashMap<NodeId, Vec<Part>>,
    /// Whether a marker may have `content` or a picture.
    markers: bool,
    /// The nodes whose style was resolved since the last look.
    stale: HashSet<NodeId>,
    /// Whether the tree changed, which can move counters and quotes.
    moved: bool,
}

/// A child of a generated box.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Part {
    Text(NodeId),
    Picture(NodeId, ImageResourceId),
}

impl Part {
    fn node(self) -> NodeId {
        match self {
            Self::Text(node) | Self::Picture(node, _) => node,
        }
    }

    fn fits(self, piece: &GeneratedPiece) -> bool {
        matches!(
            (self, piece),
            (Self::Text(_), GeneratedPiece::Text(_))
                | (Self::Picture(..), GeneratedPiece::Image(_))
        )
    }
}

impl GeneratedBoxes {
    /// Forget a node that is released.
    pub(crate) fn forget(&mut self, node: NodeId) {
        self.boxes.remove(&node);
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
const CARRIED: [PseudoElement; 4] = [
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
            .boxes
            .contains_key(&node)
            .then_some((data.pseudo_origin, *pseudo))
    }

    /// Whether `node` is a picture in the `content` of a generated box. No
    /// rule selects it.
    pub(crate) fn is_content_picture(&self, node: NodeId) -> bool {
        let data = self.document.node(node);
        data.tag == ElementTag::Image && self.generated.boxes.contains_key(&data.parent)
    }

    /// The element a press on `node` belongs to: the originating element for
    /// a generated box and for its text and pictures.
    pub(crate) fn authored_owner(&self, node: NodeId) -> NodeId {
        let mut owner = node;
        while !owner.is_none() {
            if let Some((origin, _)) = self.generated_box(owner) {
                return origin;
            }
            if self.document.node(owner).tag != ElementTag::Text && !self.is_content_picture(owner)
            {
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
        if self.generated.boxes.is_empty() {
            return None;
        }
        self.document
            .children(node)
            .find(|child| self.document.node(*child).pseudo_kind == Some(kind))
            .filter(|child| self.generated.boxes.contains_key(child))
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
        self.generated.markers |= self.rule_set.styles_pseudo_element(PseudoElement::Marker)
            || self.document.node(node).style.marker_content().is_some()
            || self.document.node(node).style.list_style_image.is_some();
        if self.rule_set.styles_pseudo_element(PseudoElement::Before)
            || self.rule_set.styles_pseudo_element(PseudoElement::After)
            || self.generated.markers
            || !self.generated.boxes.is_empty()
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
        let is_read = ["value", "start", "reversed", "type"]
            .iter()
            .any(|number| name.eq_ignore_ascii_case(number))
            || data
                .style
                .marker_style
                .as_ref()
                .is_some_and(|marker| marker.content.is_some());
        if is_marked && is_read {
            self.mark_dirty(InvalidationClass::Subtree);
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
                        self.generated.boxes.insert(made, Vec::new());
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
        self.fill_generated_boxes()?;
        Ok(())
    }

    fn fill_generated_boxes(&mut self) -> Result<(), EngineError> {
        if self.generated.boxes.is_empty() && !self.generated.markers {
            return Ok(());
        }
        let mut markers = HashMap::new();
        for (node, pieces) in self.document.generated_contents() {
            if self.document.node(node).pseudo_kind.is_none() {
                markers.insert(node, self.marker_content(pieces));
            } else if self.generated.boxes.contains_key(&node) {
                self.fill_generated_box(node, pieces)?;
            }
        }
        if self.generated.markers {
            self.write_markers(markers);
        }
        self.generated.stale.clear();
        Ok(())
    }

    /// Give `node` the content `pieces`. Its nodes stay if only their texts
    /// and pictures changed.
    fn fill_generated_box(
        &mut self,
        node: NodeId,
        mut pieces: Vec<GeneratedPiece>,
    ) -> Result<(), EngineError> {
        let parts = self.generated.boxes.get(&node).cloned().unwrap_or_default();
        if pieces.is_empty() && matches!(parts.as_slice(), [Part::Text(_)]) {
            pieces.push(GeneratedPiece::Text(String::new()));
        }
        let same = parts.len() == pieces.len()
            && parts
                .iter()
                .zip(&pieces)
                .all(|(part, piece)| part.fits(piece));
        if same {
            for (at, (part, piece)) in parts.into_iter().zip(pieces).enumerate() {
                match (part, piece) {
                    (Part::Text(text), GeneratedPiece::Text(generated)) => {
                        let handle = self.handle_for_slot(self.node_slots[&text]);
                        self.set_text(handle, generated)?;
                    }
                    (Part::Picture(picture, old), GeneratedPiece::Image(image)) if old != image => {
                        if let Some(parts) = self.generated.boxes.get_mut(&node) {
                            parts[at] = Part::Picture(picture, image);
                        }
                        self.show_content_picture(picture, image);
                    }
                    _ => {}
                }
            }
            return Ok(());
        }
        for part in parts {
            self.remove(self.handle_for_slot(self.node_slots[&part.node()]))?;
        }
        let mut made = Vec::with_capacity(pieces.len());
        for piece in pieces {
            let part = match piece {
                GeneratedPiece::Text(text) => {
                    Part::Text(self.document.append_generated_text(node, text))
                }
                GeneratedPiece::Image(image) => {
                    Part::Picture(self.document.append_generated_image(node), image)
                }
            };
            made.push(part);
        }
        self.generated.boxes.insert(node, made.clone());
        for part in made {
            self.register_native_node(part.node());
            self.refresh_inherited_styles(part.node())?;
            if let Part::Picture(picture, image) = part {
                self.show_content_picture(picture, image);
            }
        }
        self.mark_dirty(InvalidationClass::Subtree);
        Ok(())
    }

    /// The picture `image` in its natural size, once it is there.
    fn natural_picture(&self, image: ImageResourceId) -> Option<ReplacedContent> {
        let resource = self.document.registered_image(image);
        let file = self.document.image_resource(resource)?;
        let file = crate::image::probe_image(&file.bytes).ok()?;
        Some(ReplacedContent {
            resource: if file.mime_type == "image/svg+xml" {
                ReplacedResourceKind::StaticSvg(resource)
            } else {
                ReplacedResourceKind::Image(resource)
            },
            intrinsic_width: file.width,
            intrinsic_height: file.height,
            intrinsic_ratio: file.ratio,
        })
    }

    /// Show `image` in its natural size, or nothing while it isn't there.
    fn show_content_picture(&mut self, picture: NodeId, image: ImageResourceId) {
        // A picture that isn't there is an empty box on its line.
        let content = self.natural_picture(image).unwrap_or(ReplacedContent {
            resource: ReplacedResourceKind::TransparentCanvas,
            intrinsic_width: Some(0.0),
            intrinsic_height: Some(0.0),
            intrinsic_ratio: None,
        });
        self.document.set_replaced_content(picture, Some(content));
        self.mark_dirty(InvalidationClass::Intrinsic);
    }

    /// The image `image` has loaded: show it where `content` names it.
    pub(crate) fn show_loaded_content_pictures(&mut self, image: ImageResourceId) {
        let parts = self.generated.boxes.values().flatten();
        let pictures: Vec<NodeId> = parts
            .filter_map(|part| match part {
                Part::Picture(node, named) if *named == image => Some(*node),
                _ => None,
            })
            .collect();
        for picture in pictures {
            self.show_content_picture(picture, image);
        }
        if self.generated.markers {
            self.generated.moved = true;
        }
    }

    /// The `content` of a `::marker`, without the pictures that aren't there.
    fn marker_content(&self, pieces: Vec<GeneratedPiece>) -> MarkerContent {
        let pieces = pieces.into_iter().filter_map(|piece| match piece {
            GeneratedPiece::Text(text) => Some(MarkerPiece::Text(text)),
            GeneratedPiece::Image(image) => self.natural_picture(image).map(MarkerPiece::Picture),
        });
        MarkerContent::Pieces(pieces.collect())
    }

    /// Give each list item what its marker shows in place of the number or
    /// bullet, and take it from those that show these again.
    fn write_markers(&mut self, mut markers: HashMap<NodeId, MarkerContent>) {
        let mut changed = false;
        let nodes: Vec<NodeId> = self.node_slots.keys().copied().collect();
        // The items of a list show the same picture: read its size once.
        let mut pictures = HashMap::new();
        for node in nodes {
            let content = markers.remove(&node).or_else(|| {
                let style = &self.document.node(node).style;
                match &style.list_style_image {
                    Some(CssImage::Raster(image)) if style.has_list_marker() => {
                        let picture: &mut Option<_> = pictures
                            .entry(*image)
                            .or_insert_with(|| self.natural_picture(*image));
                        picture.map(MarkerContent::Image)
                    }
                    _ => None,
                }
            });
            changed |= self.document.set_marker(node, content);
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
