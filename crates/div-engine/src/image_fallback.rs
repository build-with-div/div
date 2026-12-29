//! What an `img` element without a picture shows (HTML Standard, "Rendering
//! images"): nothing while its source loads, an outline without a source,
//! and else the alternative text beside an icon.
//!
//! The text and the icon are generated nodes inside the element, so they
//! wrap, align and inherit as any other text does. They are not nodes of the
//! authored tree. Every box and picture of
//! `tests/fidelity/fixtures/image-element-v1` is one of these.

use crate::{Engine, EngineError, NodeHandle};
use div_dom::{ElementTag, NodeId, PseudoElementKind, ReplacedContent, ReplacedResourceKind};
use div_style::{
    parse_literal, value_from_computed, ComputedStyle, Display, InvalidationClass, Length,
    Overflow, OverflowClipBox, StyleProperty, StyleValue,
};
use std::collections::HashMap;

/// Why an `img` element shows no picture.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MissingImage {
    /// It has no `src`.
    NoSource,
    /// Its `src` is empty.
    EmptySource,
    /// Its image is not there yet.
    Loading,
    /// Its image could not be loaded.
    Broken,
}

/// The `img` elements without a picture.
#[derive(Default)]
pub(crate) struct ImageFallbacks(HashMap<NodeHandle, Fallback>);

struct Fallback {
    reason: MissingImage,
    /// What the element shows since the last update.
    shown: Option<Shown>,
    /// The generated children of the element.
    nodes: Vec<NodeHandle>,
}

#[derive(Debug, Clone, PartialEq)]
enum Shown {
    /// A replaced box with no natural size.
    Replaced(ReplacedResourceKind),
    /// Generated content.
    Content(Content),
}

#[derive(Debug, Clone, Default, PartialEq)]
struct Content {
    icon: bool,
    /// Whether the element keeps the size its style asks for.
    sized: bool,
    right_to_left: bool,
    /// The width, height and largest width of the outlined box around the
    /// icon.
    outline: Option<[(StyleProperty, StyleValue); 3]>,
    text: Option<String>,
}

/// The side of the icon, in CSS pixels.
const ICON: f32 = 16.0;
/// The outlined box is not drawn when it has a length below this one.
const SMALLEST_OUTLINE: f32 = 18.0;

const OUTLINE_STYLE: &[(StyleProperty, &str)] = &[
    (StyleProperty::Display, "inline-block"),
    (StyleProperty::BoxSizing, "border-box"),
    (StyleProperty::OverflowX, "hidden"),
    (StyleProperty::OverflowY, "hidden"),
    (StyleProperty::BorderTopWidth, "1px"),
    (StyleProperty::BorderRightWidth, "1px"),
    (StyleProperty::BorderBottomWidth, "1px"),
    (StyleProperty::BorderLeftWidth, "1px"),
    (StyleProperty::BorderTopStyle, "solid"),
    (StyleProperty::BorderRightStyle, "solid"),
    (StyleProperty::BorderBottomStyle, "solid"),
    (StyleProperty::BorderLeftStyle, "solid"),
    (StyleProperty::BorderTopColor, "silver"),
    (StyleProperty::BorderRightColor, "silver"),
    (StyleProperty::BorderBottomColor, "silver"),
    (StyleProperty::BorderLeftColor, "silver"),
    (StyleProperty::PaddingTop, "1px"),
    (StyleProperty::PaddingRight, "1px"),
    (StyleProperty::PaddingBottom, "1px"),
    (StyleProperty::PaddingLeft, "1px"),
];

fn replaced_box(resource: ReplacedResourceKind, side: f32) -> Option<ReplacedContent> {
    Some(ReplacedContent {
        resource,
        intrinsic_width: Some(side),
        intrinsic_height: Some(side),
        intrinsic_ratio: None,
    })
}

/// Whether the element keeps the size its style asks for, as a picture
/// would: it has both lengths, or one of them and a ratio.
fn is_sized(style: &ComputedStyle) -> bool {
    let (width, height) = (!style.width.is_auto(), !style.height.is_auto());
    (width && height) || (style.aspect_ratio.is_some() && (width || height))
}

fn too_small(length: &Length) -> bool {
    length.is_fixed() && length.value() < SMALLEST_OUTLINE
}

/// What an `img` element with this `style` and `alt` text shows.
fn wanted(reason: MissingImage, style: &ComputedStyle, alt: Option<&str>) -> Shown {
    let has_text = alt.is_some_and(|alt| !alt.is_empty());
    match reason {
        MissingImage::Loading => return Shown::Replaced(ReplacedResourceKind::TransparentCanvas),
        MissingImage::NoSource if !has_text => {
            return Shown::Replaced(ReplacedResourceKind::MissingImage)
        }
        _ => {}
    }
    let right_to_left = style.direction == div_style::Direction::Rtl;
    if has_text {
        // White space alone collapses, so it makes no line.
        let text = alt.filter(|alt| {
            style.white_space != div_style::WhiteSpace::Normal || !alt.trim_ascii().is_empty()
        });
        return Shown::Content(Content {
            icon: true,
            sized: false,
            right_to_left,
            outline: None,
            text: text.map(str::to_owned),
        });
    }
    if !is_sized(style) {
        return Shown::Content(Content {
            icon: reason == MissingImage::Broken && alt.is_none(),
            sized: false,
            right_to_left,
            ..Content::default()
        });
    }
    if too_small(&style.width) || too_small(&style.height) {
        return Shown::Content(Content {
            sized: true,
            ..Content::default()
        });
    }
    let width = if style.width.is_auto() {
        StyleValue::Length(Length::percent(100.0).into())
    } else {
        value_from_computed(style, StyleProperty::Width)
    };
    Shown::Content(Content {
        icon: true,
        sized: true,
        right_to_left,
        outline: Some([
            (StyleProperty::Width, width),
            (
                StyleProperty::Height,
                value_from_computed(style, StyleProperty::Height),
            ),
            (
                StyleProperty::MaxWidth,
                value_from_computed(style, StyleProperty::MaxWidth),
            ),
        ]),
        text: None,
    })
}

impl ImageFallbacks {
    /// How many entries it holds, for tests that look for leaks.
    pub(crate) fn retained(&self) -> usize {
        self.0.len()
    }
}

impl Engine {
    /// Show no picture in this `img` element, and what the HTML Standard
    /// has for the reason instead. [`Engine::show_image`] ends it.
    pub fn show_missing_image(
        &mut self,
        handle: NodeHandle,
        reason: MissingImage,
    ) -> Result<(), EngineError> {
        let node = self.resolve(handle)?;
        if self.is_svg_image(handle) {
            // Only a picture that failed shows a sign (`image-broken` in
            // `svg-embedded-v1`).
            let broken = matches!(reason, MissingImage::Broken);
            let sign = broken.then(|| replaced_box(ReplacedResourceKind::BrokenImageIcon, 0.0));
            self.document.set_replaced_content(node, sign.flatten());
            self.mark_dirty(InvalidationClass::Paint);
            return Ok(());
        }
        if self.document.node(node).tag != ElementTag::Image {
            return Err(EngineError::InvalidInput("not an img element"));
        }
        let fallback = self.image_fallbacks.0.entry(handle).or_insert(Fallback {
            reason,
            shown: None,
            nodes: Vec::new(),
        });
        fallback.reason = reason;
        fallback.shown = None;
        // The element is a replaced box until the next update has decided.
        self.document
            .set_replaced_content(node, replaced_box(ReplacedResourceKind::MissingImage, 0.0));
        self.mark_dirty(InvalidationClass::Intrinsic);
        Ok(())
    }

    /// Why this `img` element shows no picture, if it shows none.
    pub fn missing_image(&self, handle: NodeHandle) -> Option<MissingImage> {
        self.image_fallbacks.0.get(&handle).map(|it| it.reason)
    }

    /// The element has a picture: drop what it showed without one.
    pub(crate) fn end_image_fallback(&mut self, handle: NodeHandle) -> Result<(), EngineError> {
        let Some(fallback) = self.image_fallbacks.0.remove(&handle) else {
            return Ok(());
        };
        self.remove_fallback_nodes(fallback.nodes)?;
        let node = self.resolve(handle)?;
        self.document.node_mut(node).image_fallback = false;
        Ok(())
    }

    fn remove_fallback_nodes(&mut self, nodes: Vec<NodeHandle>) -> Result<(), EngineError> {
        for node in nodes {
            self.remove(node)?;
        }
        Ok(())
    }

    /// Give each `img` element without a picture the content its style and
    /// alternative text ask for now.
    pub(crate) fn update_image_fallbacks(&mut self) -> Result<(), EngineError> {
        if self.image_fallbacks.0.is_empty() {
            return Ok(());
        }
        let mut changes = Vec::new();
        let (document, slots) = (&self.document, &self.slots);
        self.image_fallbacks.0.retain(|handle, fallback| {
            let slot = slots
                .get(handle.index as usize)
                .filter(|slot| slot.generation == handle.generation);
            let Some(node) = slot.and_then(|slot| slot.node) else {
                return false;
            };
            let style = document.node(node).computed_style();
            let wanted = wanted(fallback.reason, style, document.attribute(node, "alt"));
            if fallback.shown.as_ref() != Some(&wanted) {
                changes.push((*handle, node, wanted));
            }
            true
        });
        if changes.is_empty() {
            return Ok(());
        }
        changes.sort_by_key(|(handle, ..)| handle.index);
        for (handle, node, wanted) in changes {
            self.change_image_fallback(handle, node, wanted)?;
        }
        self.apply_pending_selector_restyle()
    }

    fn change_image_fallback(
        &mut self,
        handle: NodeHandle,
        node: NodeId,
        wanted: Shown,
    ) -> Result<(), EngineError> {
        let old = self
            .image_fallbacks
            .0
            .get_mut(&handle)
            .map(|fallback| std::mem::take(&mut fallback.nodes));
        self.remove_fallback_nodes(old.unwrap_or_default())?;
        let nodes = match &wanted {
            Shown::Replaced(resource) => {
                self.document
                    .set_replaced_content(node, replaced_box(*resource, 0.0));
                self.document.node_mut(node).image_fallback = false;
                Vec::new()
            }
            Shown::Content(content) => {
                self.document.set_replaced_content(node, None);
                self.document.node_mut(node).image_fallback = true;
                self.create_fallback_content(handle, content)?
            }
        };
        if let Some(fallback) = self.image_fallbacks.0.get_mut(&handle) {
            fallback.nodes = nodes;
            fallback.shown = Some(wanted);
        }
        self.mark_dirty(InvalidationClass::Intrinsic);
        Ok(())
    }

    /// The icon floats, so the text runs beside it and then below it.
    fn create_fallback_content(
        &mut self,
        image: NodeHandle,
        content: &Content,
    ) -> Result<Vec<NodeHandle>, EngineError> {
        let mut nodes = Vec::new();
        let mut parent = image;
        if let Some(size) = &content.outline {
            parent = self.create_element(ElementTag::Span)?;
            self.style_fallback_node(parent, OUTLINE_STYLE)?;
            for (property, value) in size {
                self.set_property(parent, *property, value.clone())?;
            }
            self.adopt_fallback_node(image, image, parent)?;
            nodes.push(parent);
        }
        if content.icon {
            let icon = self.create_element(ElementTag::Image)?;
            let side = if content.right_to_left {
                "right"
            } else {
                "left"
            };
            self.style_fallback_node(
                icon,
                &[
                    (StyleProperty::Display, "block"),
                    (StyleProperty::Float, side),
                ],
            )?;
            let node = self.resolve(icon)?;
            self.document.set_replaced_content(
                node,
                replaced_box(ReplacedResourceKind::BrokenImageIcon, ICON),
            );
            self.adopt_fallback_node(image, parent, icon)?;
            if parent == image {
                nodes.push(icon);
            }
        }
        if let Some(text) = &content.text {
            let text = self.create_text(text.as_str())?;
            self.adopt_fallback_node(image, image, text)?;
            nodes.push(text);
        }
        Ok(nodes)
    }

    fn style_fallback_node(
        &mut self,
        node: NodeHandle,
        style: &[(StyleProperty, &str)],
    ) -> Result<(), EngineError> {
        for (property, value) in style {
            let value = parse_literal(*property, value)
                .map_err(|_| EngineError::InvalidInput("a fallback style is not valid"))?;
            self.set_property(node, *property, value)?;
        }
        Ok(())
    }

    fn adopt_fallback_node(
        &mut self,
        image: NodeHandle,
        parent: NodeHandle,
        child: NodeHandle,
    ) -> Result<(), EngineError> {
        let origin = self.resolve(image)?;
        let node = self.resolve(child)?;
        let data = self.document.node_mut(node);
        data.pseudo_kind = Some(PseudoElementKind::ImageFallback);
        data.pseudo_origin = origin;
        self.append_child(parent, child)
    }

    /// For layout and paint, make an element with fallback content the box
    /// that holds it. An inline one that is not sized as a picture sizes
    /// itself to its content, whatever its style says; the computed style
    /// does not change. Returns what [`Self::restore_image_styles`] needs.
    pub(crate) fn use_image_fallback_styles(&mut self) -> Vec<(NodeId, ComputedStyle)> {
        let mut saved = Vec::new();
        for (handle, fallback) in &self.image_fallbacks.0 {
            let Some(Shown::Content(content)) = &fallback.shown else {
                continue;
            };
            let Ok(node) = self.resolve(*handle) else {
                continue;
            };
            saved.push((node, self.document.node(node).style.clone()));
            self.document.update_resolved_style(node, |style| {
                if style.display == Display::Inline {
                    style.display = Display::InlineBlock;
                    if !content.sized {
                        style.width = Length::auto();
                        style.height = Length::auto();
                        style.aspect_ratio = None;
                    }
                }
                // The text and the icon are not laid out in columns
                // (`image-*` of `nested-columns-v1`).
                style.column_count = None;
                style.column_width = None;
                // The icon is a float, and the element contains it.
                if style.display == Display::Block {
                    style.display = Display::FlowRoot;
                }
                if style.overflow_x == Overflow::Visible && style.overflow_y == Overflow::Visible {
                    style.overflow_x = Overflow::Clip;
                    style.overflow_y = Overflow::Clip;
                    style.overflow_clip_box = OverflowClipBox::ContentBox;
                    style.overflow_clip_margin = 0.0;
                }
            });
        }
        saved
    }

    pub(crate) fn restore_image_styles(&mut self, saved: Vec<(NodeId, ComputedStyle)>) {
        for (node, style) in saved {
            self.document.node_mut(node).style = style;
        }
    }

    /// The element a generated node belongs to, for an event at it.
    pub(crate) fn image_of_fallback(document: &div_dom::Document, node: NodeId) -> NodeId {
        let data = document.node(node);
        if data.pseudo_kind == Some(PseudoElementKind::ImageFallback) {
            data.pseudo_origin
        } else {
            node
        }
    }
}
