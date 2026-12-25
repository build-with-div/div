//! The top layer's user agent rules and paint order (HTML Standard, "The
//! dialog element" rendering section; CSS Position 4, "Top Layer").
//!
//! A modal dialog is kept inside the viewport with `max-width` and
//! `max-height` of `calc(100% - 6px - 2em)`. Each top-layer element has a
//! `::backdrop` box that covers the viewport right below it; a dialog's
//! default backdrop dims the page with `rgba(0, 0, 0, 0.1)`.

use crate::hit_geometry::WorldTransform;
use crate::rule_cascade::fold;
use crate::{Engine, EngineError, HitEntry, NodeHandle};
use div_dom::{NodeId, TopLayerBox};
use div_style::selector::{Compound, PseudoClass, PseudoElement, Selector, SimpleSelector};
use div_style::stylesheet::{CascadeOrigin, StyleRule, StyleSheet};
use div_style::{
    parse_style_attribute, AuthoredStyleDeclarations, ComputedStyle, Declaration,
    InvalidationClass, Style,
};
use std::collections::HashMap;

/// Every `::backdrop` in the user agent rules: a fixed box over the
/// viewport.
const BACKDROP_DECLARATIONS: &str =
    "display: block; position: fixed; top: 0px; right: 0px; bottom: 0px; left: 0px";

/// A dialog's `::backdrop` in the user agent rules.
const DIALOG_BACKDROP_DECLARATIONS: &str = "background-color: rgba(0, 0, 0, 0.1)";

/// The `::backdrop` declarations authors set, per element.
#[derive(Debug, Default)]
pub(crate) struct Backdrops {
    authored: HashMap<NodeHandle, Style>,
}

/// `dialog:modal`'s declarations in the top layer's user agent rules.
const MODAL_DIALOG_DECLARATIONS: &str =
    "max-width: calc(100% - 6px - 2em); max-height: calc(100% - 6px - 2em)";

/// Declarations for a user agent rule; every one must parse.
pub(crate) fn user_agent_declarations(text: &str) -> Result<Style, EngineError> {
    let parsed = parse_style_attribute(text);
    if !parsed.dropped.is_empty() || !parsed.custom.is_empty() {
        return Err(EngineError::InvalidInput(
            "a top layer user agent declaration does not parse",
        ));
    }
    Ok(parsed
        .declarations
        .into_iter()
        .map(|declaration| Declaration {
            property: declaration.property,
            value: declaration.value,
        })
        .collect())
}

/// The top layer's user agent sheet: `dialog:modal`'s maximum size.
pub(crate) fn top_layer_user_agent_sheet() -> Result<StyleSheet, EngineError> {
    let modal_dialog = Selector {
        subject: Compound {
            simple: vec![
                SimpleSelector::Tag("dialog".into()),
                SimpleSelector::PseudoClass(PseudoClass::Modal),
            ],
        },
        ancestors: Vec::new(),
        pseudo_element: None,
    };
    Ok(
        StyleSheet::new(CascadeOrigin::UserAgent).with_rule(StyleRule::new(
            vec![modal_dialog],
            user_agent_declarations(MODAL_DIALOG_DECLARATIONS)?,
        )),
    )
}

impl Engine {
    /// The element whose font size `rem` refers to (CSS Values 4): the
    /// document element, or the viewport in a document without one.
    pub(crate) fn rem_root(&self) -> NodeId {
        self.document
            .document_element()
            .unwrap_or(self.document.root())
    }

    /// The size of a `rem` in CSS pixels.
    pub(crate) fn root_font_size(&self) -> f32 {
        self.document
            .node(self.rem_root())
            .computed_style()
            .font_size
    }

    /// Adopt the top layer's user agent rules beside the dialog rules.
    pub(crate) fn adopt_top_layer_user_agent_sheet(&mut self) -> Result<(), EngineError> {
        let sheet = top_layer_user_agent_sheet()?;
        self.adopt_style_sheet(&sheet)
            .map_err(|_| EngineError::InvalidInput("the top layer user agent sheet is rejected"))?;
        Ok(())
    }

    /// Set the declarations of `handle`'s `::backdrop`, replacing earlier
    /// ones. They apply while the element is in the top layer, over the
    /// user agent's (a dialog's backdrop is `rgba(0, 0, 0, 0.1)`).
    pub fn set_backdrop_style(
        &mut self,
        handle: NodeHandle,
        style: &Style,
    ) -> Result<(), EngineError> {
        self.resolve(handle)?;
        Self::canonical_declarations(style)?;
        self.backdrops.authored.insert(handle, style.clone());
        self.mark_backdrops_dirty();
        Ok(())
    }

    /// A backdrop's box also takes presses.
    fn mark_backdrops_dirty(&mut self) {
        self.dirty.hit_test = true;
        self.mark_dirty(InvalidationClass::Paint);
    }

    /// Ask for a frame if a restyle changed a `::backdrop`. A rule for one
    /// changes no element's own style.
    pub(crate) fn note_backdrop_changes(&mut self) -> Result<(), EngineError> {
        for entry in self.document.top_layer() {
            // A removed element's entry goes at the next update.
            let Some(&index) = self.node_slots.get(&entry.node) else {
                continue;
            };
            let backdrop = self.compute_backdrop(self.handle_for_slot(index), entry.node)?;
            if backdrop != entry.backdrop {
                self.mark_backdrops_dirty();
                return Ok(());
            }
        }
        Ok(())
    }

    /// The computed style of `handle`'s `::backdrop`, or `None` while the
    /// element is not in the top layer.
    pub fn backdrop_style(
        &mut self,
        handle: NodeHandle,
    ) -> Result<Option<ComputedStyle>, EngineError> {
        let node = self.resolve(handle)?;
        self.update()?;
        Ok(self
            .document
            .top_layer()
            .iter()
            .find(|entry| entry.node == node)
            .map(|entry| entry.backdrop.clone()))
    }

    /// Give layout and paint the current top layer and its backdrops.
    pub(crate) fn sync_top_layer_to_document(&mut self) -> Result<(), EngineError> {
        let stale: Vec<_> = self
            .backdrops
            .authored
            .keys()
            .copied()
            .filter(|handle| self.resolve(*handle).is_err())
            .collect();
        for handle in stale {
            self.backdrops.authored.remove(&handle);
        }
        let elements = self.rendering_top_layer();
        let mut boxes = Vec::with_capacity(elements.len());
        for handle in elements {
            let node = self.resolve(handle)?;
            let backdrop = self.compute_backdrop(handle, node)?;
            boxes.push(TopLayerBox::new(node, backdrop, self.document.zoom()));
        }
        self.document.set_top_layer(boxes);
        Ok(())
    }

    /// `::backdrop` inherits from its element (CSS Position 4): the user
    /// agent's declarations, then the style sheets' `::backdrop` rules, then
    /// what [`Engine::set_backdrop_style`] set, like a `style` attribute:
    /// over normal rules and under important ones.
    fn compute_backdrop(
        &self,
        handle: NodeHandle,
        node: NodeId,
    ) -> Result<ComputedStyle, EngineError> {
        let origin = self.document.node(node).computed_style().clone();
        let root_font = self.root_font_size();
        let viewport = (
            self.viewport.logical_width() as f32,
            self.viewport.logical_height() as f32,
        );
        // One cascade: a custom property's winner is known before any
        // `var()` is replaced (CSS Variables 1).
        let none = AuthoredStyleDeclarations::default();
        let user_agent = |text| Self::canonical_declarations(&user_agent_declarations(text)?);
        let mut base = user_agent(BACKDROP_DECLARATIONS)?;
        // A dialog shown as a popover keeps the popover's transparent
        // backdrop (`:popover-open::backdrop`).
        let is_modal = self.is_modal_dialog(handle)?;
        if is_modal {
            let dialog = user_agent(DIALOG_BACKDROP_DECLARATIONS)?;
            fold(&dialog, &mut base, &none, &none)?;
        }
        let authored = self.backdrops.authored.get(&handle);
        let declared = authored.map(Self::canonical_declarations).transpose()?;
        let ruled = self.pseudo_element_declarations(
            handle,
            PseudoElement::Backdrop,
            base.clone(),
            declared.as_ref(),
        )?;
        let mut declarations = match ruled {
            Some(ruled) => ruled,
            None => {
                let mut out = base.clone();
                if let Some(declared) = &declared {
                    fold(declared, &mut out, &base, &none)?;
                }
                out
            }
        };
        // A popover's backdrop is never hit: the user agent's
        // `pointer-events: none !important` wins over author rules.
        if self.is_popover_showing(handle)? && !is_modal {
            let important = user_agent(crate::popover::POPOVER_BACKDROP_DECLARATIONS)?;
            fold(&important, &mut declarations, &none, &none)?;
        }
        let mut backdrop = ComputedStyle::for_pseudo(&origin);
        backdrop.inherit_properties_from(&origin);
        self.resolve_native_declarations(
            backdrop,
            &declarations,
            &origin,
            root_font,
            viewport,
            false,
        )
    }

    /// The hit-test list with the top layer last, in its order. Each
    /// element's `::backdrop` box lies below it; a press on the backdrop
    /// targets the element.
    pub(crate) fn order_top_layer_hits(&self, entries: Vec<HitEntry>) -> Vec<HitEntry> {
        let top: Vec<NodeId> = self
            .document
            .top_layer()
            .iter()
            .map(|entry| entry.node)
            .collect();
        // Hit testing works in the device pixels of the layout.
        let (width, height) = self.device_viewport().logical_size();
        let (width, height) = (width as f32, height as f32);
        // Each hittable backdrop's box, as `(x, y, width, height)`.
        let backdrops: Vec<Option<(f32, f32, f32, f32)>> = self
            .document
            .top_layer()
            .iter()
            .map(|entry| {
                let backdrop = &entry.used_backdrop;
                (backdrop.display != div_style::Display::None
                    && backdrop.visibility == div_style::Visibility::Visible
                    && backdrop.pointer_events != div_style::PointerEvents::None)
                    .then(|| div_dom::backdrop_rect(backdrop, width, height))
            })
            .collect();
        if top.is_empty() {
            return entries;
        }
        let mut page = Vec::with_capacity(entries.len() + top.len());
        let mut layers: Vec<Vec<HitEntry>> = top.iter().map(|_| Vec::new()).collect();
        for entry in entries {
            match self.top_layer_index(&top, entry.node) {
                Some(index) => layers[index].push(entry),
                None => page.push(entry),
            }
        }
        for ((node, layer), backdrop) in top.into_iter().zip(layers).zip(backdrops) {
            // An element that is not rendered has no backdrop.
            if layer.is_empty() {
                continue;
            }
            if let Some((x, y, width, height)) = backdrop {
                page.push(HitEntry {
                    node,
                    world_to_local: WorldTransform::translate(-f64::from(x), -f64::from(y)),
                    width,
                    height,
                    clips: Default::default(),
                    takes_hits: true,
                    outer_svg: false,
                    key: Default::default(),
                });
            }
            page.extend(layer);
        }
        page
    }

    /// Which top-layer element `node` belongs to: its nearest inclusive
    /// ancestor in the top layer.
    fn top_layer_index(&self, top: &[NodeId], node: NodeId) -> Option<usize> {
        let mut current = node;
        while !current.is_none() {
            if let Some(index) = top.iter().position(|&element| element == current) {
                return Some(index);
            }
            current = self.document.node(current).parent;
        }
        None
    }
}
