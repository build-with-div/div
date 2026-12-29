//! The `<canvas>` element's engine half (RFC 0008 §2), from Blink's
//! `HTMLCanvasElement` (Apple BSD) and `CanvasRenderingContextHost` (Chromium
//! BSD): the canvas table, bitmap size, reset and slot lifetime.
//!
//! Upstream files (Chromium 147.0.7727.50):
//! `core/html/canvas/html_canvas_element.h`, `html_canvas_element.cc` and
//! `canvas_rendering_context_host.cc`.

use std::collections::HashMap;

use div_canvas::{CanvasImage, CanvasRenderingContext2D};
use div_dom::{CanvasSlotId, ElementTag, NodeId, ReplacedContent, ReplacedResourceKind};

use crate::{Engine, EngineError, InvalidationClass, NodeHandle};

/// `kDefaultCanvasWidth`.
const DEFAULT_WIDTH: u32 = 300;
/// `kDefaultCanvasHeight`.
const DEFAULT_HEIGHT: u32 = 150;
/// `IsValidImageSize`'s `kMaxCanvasArea`.
const MAX_CANVAS_AREA: u64 = 32768 * 8192;
/// `IsValidImageSize`'s `kMaxSkiaDim`.
const MAX_SKIA_DIMENSION: u32 = 65535;

/// HTML's rules for parsing non-negative integers, as
/// `ParseHTMLNonNegativeInteger`: leading ASCII whitespace, an optional sign,
/// then digits up to the first other character.
fn parse_non_negative_integer(value: &str) -> Option<u32> {
    let bytes = value.as_bytes();
    let mut position = bytes
        .iter()
        .position(|byte| !matches!(byte, b' ' | b'\t' | b'\n' | 0x0c | b'\r'))?;
    let negative = match bytes[position] {
        b'-' => {
            position += 1;
            true
        }
        b'+' => {
            position += 1;
            false
        }
        _ => false,
    };
    let digits = bytes[position..]
        .iter()
        .take_while(|byte| byte.is_ascii_digit());
    let mut result = 0_u64;
    let mut count = 0;
    for digit in digits {
        result = result * 10 + u64::from(digit - b'0');
        if result > u64::from(u32::MAX) {
            return None;
        }
        count += 1;
    }
    if count == 0 || (negative && result != 0) {
        return None;
    }
    Some(result as u32)
}

/// A `width` or `height` attribute's bitmap dimension: the rules for parsing
/// non-negative integers, with the default for a missing, invalid or too
/// large value.
fn bitmap_dimension(value: Option<&str>, default: u32) -> u32 {
    value
        .and_then(parse_non_negative_integer)
        .filter(|dimension| *dimension <= 0x7fff_ffff)
        .unwrap_or(default)
}

/// Whether a context can hold this size. An empty canvas has no pixels but a
/// working context. Past `IsValidImageSize`'s limits the context is lost.
fn context_can_hold(width: u32, height: u32) -> bool {
    width == 0
        || height == 0
        || (u64::from(width) * u64::from(height) <= MAX_CANVAS_AREA
            && width <= MAX_SKIA_DIMENSION
            && height <= MAX_SKIA_DIMENSION)
}

fn replaced_content(slot: CanvasSlotId, width: u32, height: u32) -> ReplacedContent {
    let (width, height) = (width as f32, height as f32);
    ReplacedContent {
        resource: ReplacedResourceKind::Canvas(slot),
        intrinsic_width: Some(width),
        intrinsic_height: Some(height),
        intrinsic_ratio: (width > 0.0 && height > 0.0).then_some((width, height)),
    }
}

/// `CanvasRenderingContext2DSettings`: what a canvas's first
/// `getContext("2d")` asked for. Later calls cannot change it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct CanvasContextSettings {
    /// `alpha`: `false` makes the bitmap opaque, black until drawn.
    pub alpha: bool,
    /// `willReadFrequently`: kept for `getContextAttributes`. Div's canvas is
    /// always in CPU memory.
    pub will_read_frequently: bool,
    /// `desynchronized`: kept for `getContextAttributes`. Div's canvas is
    /// already synchronous.
    pub desynchronized: bool,
}

impl Default for CanvasContextSettings {
    fn default() -> Self {
        Self {
            alpha: true,
            will_read_frequently: false,
            desynchronized: false,
        }
    }
}

struct CanvasEntry {
    width: u32,
    height: u32,
    /// The first `getContext` call's `alpha`, which later calls cannot change.
    alpha: bool,
    /// The first `getContext` call's other settings.
    settings: CanvasContextSettings,
    context: Option<CanvasRenderingContext2D>,
    /// A context was requested but the bitmap size cannot be allocated.
    context_lost: bool,
    /// The context's content version in the document's frame.
    committed_version: Option<u64>,
}

/// The frame a context shows: its snapshot, or before the first draw nothing,
/// except that an opaque (`alpha: false`) canvas is black from the start.
fn frame_of(context: &mut CanvasRenderingContext2D, alpha: bool) -> Option<div_dom::CanvasFrame> {
    match context.snapshot() {
        Some(snapshot) => Some(div_paint::canvas_frame(snapshot.image().clone())),
        None if !alpha => div_paint::opaque_black_canvas_frame(context.width(), context.height()),
        None => None,
    }
}

/// What an element is as a `CanvasImageSource` (HTML Standard, "check the
/// usability of the image argument").
#[derive(Clone)]
pub enum CanvasSource {
    /// The image to draw.
    Image(CanvasImage),
    /// Nothing to draw, which is no error: an `<img>` without a `src`, a
    /// canvas without pixels.
    Empty,
    /// An `<img>` whose `src` names no picture that decodes: an
    /// `InvalidStateError`.
    Broken,
}

impl CanvasSource {
    /// The image, if there is one.
    pub fn image(self) -> Option<CanvasImage> {
        match self {
            Self::Image(image) => Some(image),
            Self::Empty | Self::Broken => None,
        }
    }

    fn or_empty(image: Option<CanvasImage>) -> Self {
        image.map_or(Self::Empty, Self::Image)
    }
}

/// Per element: the bitmap size and the context. Indexed by [`CanvasSlotId`].
#[derive(Default)]
pub(crate) struct CanvasTable {
    entries: Vec<Option<CanvasEntry>>,
    free: Vec<u32>,
    /// Image resources decoded as canvas image sources, by content hash.
    decoded: HashMap<String, CanvasImage>,
}

impl CanvasTable {
    /// How many entries it holds, for tests that look for leaks.
    pub(crate) fn retained(&self) -> usize {
        self.entries.len() + self.decoded.len()
    }

    fn allocate(&mut self, width: u32, height: u32) -> CanvasSlotId {
        let entry = CanvasEntry {
            width,
            height,
            alpha: true,
            settings: CanvasContextSettings::default(),
            context: None,
            context_lost: false,
            committed_version: None,
        };
        if let Some(index) = self.free.pop() {
            self.entries[index as usize] = Some(entry);
            return CanvasSlotId::new(index);
        }
        self.entries.push(Some(entry));
        CanvasSlotId::new(self.entries.len() as u32 - 1)
    }

    fn release(&mut self, slot: CanvasSlotId) {
        if let Some(entry) = self.entries.get_mut(slot.index()) {
            if entry.take().is_some() {
                self.free.push(slot.index() as u32);
            }
        }
    }

    fn entry_mut(&mut self, slot: CanvasSlotId) -> &mut CanvasEntry {
        self.entries[slot.index()]
            .as_mut()
            .expect("a node's canvas slot is live")
    }
}

impl Engine {
    /// The node's canvas slot, while it holds one.
    pub(crate) fn canvas_slot(&self, node: NodeId) -> Option<CanvasSlotId> {
        match self.document.node(node).replaced?.resource {
            ReplacedResourceKind::Canvas(slot) => Some(slot),
            _ => None,
        }
    }

    /// A new `<canvas>`: a slot and the default 300×150 replaced size.
    pub(crate) fn initialize_canvas_element(&mut self, node: NodeId) {
        let slot = self.canvases.allocate(DEFAULT_WIDTH, DEFAULT_HEIGHT);
        self.document.set_replaced_content(
            node,
            Some(replaced_content(slot, DEFAULT_WIDTH, DEFAULT_HEIGHT)),
        );
    }

    /// Frees the node's canvas entry and frame, or its frame of video.
    pub(crate) fn release_canvas_slot(&mut self, node: NodeId) {
        self.document.clear_video_frame(node);
        if let Some(slot) = self.canvas_slot(node) {
            self.canvases.release(slot);
            self.document.clear_canvas_frame(slot);
        }
    }

    /// Called before `replaced` is overwritten with `next`, which frees the
    /// slot unless `next` keeps it.
    pub(crate) fn release_overwritten_canvas_slot(
        &mut self,
        node: NodeId,
        next: Option<ReplacedContent>,
    ) {
        if !next.is_some_and(|content| content.resource == ReplacedResourceKind::VideoFrame) {
            self.document.clear_video_frame(node);
        }
        let Some(slot) = self.canvas_slot(node) else {
            return;
        };
        if !next.is_some_and(|content| content.resource == ReplacedResourceKind::Canvas(slot)) {
            self.release_canvas_slot(node);
        }
    }

    /// `clone_subtree` overwrites a new node with its source's data. The clone
    /// keeps the blank slot it was created with, sized from the copied
    /// attributes. If the source no longer holds a canvas slot, that unused
    /// slot is freed.
    pub(crate) fn finish_canvas_clone(&mut self, node: NodeId, fresh: Option<ReplacedContent>) {
        let Some(ReplacedResourceKind::Canvas(slot)) = fresh.map(|content| content.resource) else {
            return;
        };
        if self.canvas_slot(node).is_none() {
            self.canvases.release(slot);
            self.document.clear_canvas_frame(slot);
            return;
        }
        let width = bitmap_dimension(self.document.attribute(node, "width"), DEFAULT_WIDTH);
        let height = bitmap_dimension(self.document.attribute(node, "height"), DEFAULT_HEIGHT);
        let entry = self.canvases.entry_mut(slot);
        entry.width = width;
        entry.height = height;
        self.document
            .set_replaced_content(node, Some(replaced_content(slot, width, height)));
    }

    /// The HTML Standard's rule for the `width` and `height` attributes:
    /// setting either, even to its current value, sets the bitmap dimensions
    /// again, which resets the bitmap and the context. `name` is lowercase.
    pub(crate) fn canvas_size_attribute_assigned(&mut self, node: NodeId, name: &str) {
        if !matches!(name, "width" | "height") {
            return;
        }
        let Some(slot) = self.canvas_slot(node) else {
            return;
        };
        let width = bitmap_dimension(self.document.attribute(node, "width"), DEFAULT_WIDTH);
        let height = bitmap_dimension(self.document.attribute(node, "height"), DEFAULT_HEIGHT);
        let fonts = self.document.font_collection().clone();
        let entry = self.canvases.entry_mut(slot);
        let size_changed = (entry.width, entry.height) != (width, height);
        entry.width = width;
        entry.height = height;
        entry.committed_version = None;
        if entry.context.is_some() || entry.context_lost {
            let reset = context_can_hold(width, height)
                && match entry.context.as_mut() {
                    Some(context) => context.set_bitmap_dimensions(width as i32, height as i32),
                    None => {
                        entry.context = CanvasRenderingContext2D::with_fonts_and_alpha(
                            width as i32,
                            height as i32,
                            fonts,
                            entry.alpha,
                        );
                        entry.context.is_some()
                    }
                };
            entry.context_lost = !reset;
            if !reset {
                entry.context = None;
            }
        }
        self.document.clear_canvas_frame(slot);
        if size_changed {
            self.document
                .set_replaced_content(node, Some(replaced_content(slot, width, height)));
            self.mark_dirty(InvalidationClass::Intrinsic);
        } else {
            self.mark_dirty(InvalidationClass::Paint);
        }
    }

    /// The canvas's 2D context, created on first use with `alpha`. There is
    /// one per canvas, and later calls' `alpha` is ignored. `None` means the
    /// context is lost, because the bitmap size is past Chromium's limits.
    /// Fails if the node holds no canvas slot.
    pub fn canvas_context_2d(
        &mut self,
        handle: NodeHandle,
        alpha: bool,
    ) -> Result<Option<&mut CanvasRenderingContext2D>, EngineError> {
        self.canvas_context_2d_with_settings(
            handle,
            CanvasContextSettings {
                alpha,
                ..CanvasContextSettings::default()
            },
        )
    }

    /// [`Engine::canvas_context_2d`] with every setting of the first call
    /// kept, for `getContextAttributes`.
    pub fn canvas_context_2d_with_settings(
        &mut self,
        handle: NodeHandle,
        settings: CanvasContextSettings,
    ) -> Result<Option<&mut CanvasRenderingContext2D>, EngineError> {
        let alpha = settings.alpha;
        let node = self.resolve(handle)?;
        let slot = self
            .canvas_slot(node)
            .ok_or(EngineError::InvalidInput("not a canvas element"))?;
        let entry = self.canvases.entry_mut(slot);
        if entry.context.is_none() && !entry.context_lost {
            entry.alpha = alpha;
            entry.settings = settings;
            if context_can_hold(entry.width, entry.height) {
                let (width, height) = (entry.width as i32, entry.height as i32);
                let fonts = self.document.font_collection().clone();
                let entry = self.canvases.entry_mut(slot);
                entry.context =
                    CanvasRenderingContext2D::with_fonts_and_alpha(width, height, fonts, alpha);
            }
            let entry = self.canvases.entry_mut(slot);
            entry.context_lost = entry.context.is_none();
        }
        Ok(self.canvases.entry_mut(slot).context.as_mut())
    }

    /// The canvas's bitmap size, from its `width` and `height` attributes
    /// (300 by 150 by default). Fails if the node holds no canvas slot.
    pub fn canvas_bitmap_size(&self, handle: NodeHandle) -> Result<(u32, u32), EngineError> {
        let node = self.resolve(handle)?;
        let slot = self
            .canvas_slot(node)
            .ok_or(EngineError::InvalidInput("not a canvas element"))?;
        let entry = self.canvases.entries[slot.index()]
            .as_ref()
            .expect("a node's canvas slot is live");
        Ok((entry.width, entry.height))
    }

    /// The settings of the canvas's first `getContext("2d")`, or `None`
    /// before it. Fails if the node holds no canvas slot.
    pub fn canvas_context_settings(
        &self,
        handle: NodeHandle,
    ) -> Result<Option<CanvasContextSettings>, EngineError> {
        let node = self.resolve(handle)?;
        let slot = self
            .canvas_slot(node)
            .ok_or(EngineError::InvalidInput("not a canvas element"))?;
        let entry = self.canvases.entries[slot.index()]
            .as_ref()
            .expect("a node's canvas slot is live");
        Ok((entry.context.is_some() || entry.context_lost).then_some(entry.settings))
    }

    /// The element as a `CanvasImageSource` for `drawImage` or
    /// `createPattern`: a `<canvas>`'s bitmap now (transparent before its
    /// first `getContext`), an `<img>`'s picture or a `<video>`'s frame.
    /// Fails for any other node.
    pub fn canvas_image_source(&mut self, handle: NodeHandle) -> Result<CanvasSource, EngineError> {
        let node = self.resolve(handle)?;
        if let Some(source) = self.video_canvas_source(node) {
            return Ok(source);
        }
        if let Some(slot) = self.canvas_slot(node) {
            let entry = self.canvases.entry_mut(slot);
            let (width, height) = (entry.width, entry.height);
            if entry.context_lost || width == 0 || height == 0 {
                return Ok(CanvasSource::Empty);
            }
            return Ok(CanvasSource::or_empty(match entry.context.as_mut() {
                Some(context) => context.image_source().ok(),
                None => CanvasRenderingContext2D::new(width as i32, height as i32)
                    .and_then(|mut blank| blank.image_source().ok()),
            }));
        }
        let Some(ReplacedContent {
            resource: ReplacedResourceKind::Image(id) | ReplacedResourceKind::StaticSvg(id),
            ..
        }) = self.document.node(node).replaced
        else {
            if self.element_tag(handle)? != ElementTag::Image {
                return Err(EngineError::InvalidInput(
                    "not an image, canvas or video element",
                ));
            }
            if let Some(reason) = self.missing_image(handle) {
                return Ok(if reason == crate::MissingImage::Broken {
                    CanvasSource::Broken
                } else {
                    CanvasSource::Empty
                });
            }
            // An empty or missing `src` is the unavailable state, and any
            // other without a picture the broken one.
            let named = self
                .attribute(handle, "src")?
                .is_some_and(|src| !src.is_empty());
            return Ok(if named {
                CanvasSource::Broken
            } else {
                CanvasSource::Empty
            });
        };
        let Some(resource) = self.document.image_resource(id) else {
            return Ok(CanvasSource::Empty);
        };
        if let Some(image) = self.canvases.decoded.get(&resource.sha256) {
            return Ok(CanvasSource::Image(image.clone()));
        }
        let image = if resource.mime_type == "image/svg+xml" {
            match div_paint::image_resource::svg_resource_picture(&self.document, id) {
                // A picture with no width or no height is usable but bad:
                // nothing is drawn and `createPattern` gives null.
                Ok((_, width, height)) if width <= 0.0 || height <= 0.0 => {
                    return Ok(CanvasSource::Empty);
                }
                Ok((picture, width, height)) => CanvasImage::from_picture(picture, width, height),
                Err(_) => None,
            }
        } else {
            CanvasImage::decode(&resource.bytes)
        };
        let Some(image) = image else {
            return Ok(CanvasSource::Broken);
        };
        self.canvases
            .decoded
            .retain(|sha256, _| self.document.shows_image_content(sha256));
        self.canvases
            .decoded
            .insert(resource.sha256.clone(), image.clone());
        Ok(CanvasSource::Image(image))
    }

    /// Whether a canvas was drawn on since its bitmap was last committed, so
    /// the next frame would show something new.
    pub fn has_uncommitted_canvas_frames(&self) -> bool {
        self.canvases.entries.iter().flatten().any(|entry| {
            entry
                .context
                .as_ref()
                .is_some_and(|context| entry.committed_version != Some(context.content_version()))
        })
    }

    /// Commits every canvas whose bitmap changed since its last commit, as
    /// [`Engine::commit_canvas_frame`] does for one. A frame shows what was
    /// drawn before it, so [`Engine::scene`] calls this first.
    pub(crate) fn commit_drawn_canvas_frames(&mut self) {
        // A decoded picture is large: it goes with the last element that
        // shows the image.
        self.canvases
            .decoded
            .retain(|sha256, _| self.document.shows_image_content(sha256));
        let mut changed = false;
        for (index, entry) in self.canvases.entries.iter_mut().enumerate() {
            let Some(entry) = entry.as_mut() else {
                continue;
            };
            let Some(context) = entry.context.as_mut() else {
                continue;
            };
            // This frame ends for the text caches, also of a canvas that only
            // measured text.
            context.did_switch_frame();
            let version = context.content_version();
            if entry.committed_version == Some(version) {
                continue;
            }
            entry.committed_version = Some(version);
            let slot = CanvasSlotId::new(index as u32);
            match frame_of(context, entry.alpha) {
                Some(frame) => self.document.set_canvas_frame(slot, frame),
                None => self.document.clear_canvas_frame(slot),
            }
            changed = true;
        }
        if changed {
            self.mark_dirty(InvalidationClass::Paint);
        }
    }

    /// Puts the canvas's current bitmap in the document for the next paint.
    /// Does nothing when the bitmap has not changed since the last commit.
    /// Fails if the node holds no canvas slot.
    pub fn commit_canvas_frame(&mut self, handle: NodeHandle) -> Result<(), EngineError> {
        let node = self.resolve(handle)?;
        let slot = self
            .canvas_slot(node)
            .ok_or(EngineError::InvalidInput("not a canvas element"))?;
        let entry = self.canvases.entry_mut(slot);
        let Some(context) = entry.context.as_mut() else {
            return Ok(());
        };
        let version = context.content_version();
        if entry.committed_version == Some(version) {
            return Ok(());
        }
        entry.committed_version = Some(version);
        match frame_of(context, entry.alpha) {
            Some(frame) => self.document.set_canvas_frame(slot, frame),
            None => self.document.clear_canvas_frame(slot),
        }
        self.mark_dirty(InvalidationClass::Paint);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dimensions_follow_the_html_integer_rules() {
        for (value, expected) in [
            ("10", 10),
            (" 10", 10),
            ("\t10", 10),
            ("10px", 10),
            ("10.9", 10),
            ("+10", 10),
            ("-0", 0),
            ("-1", 300),
            ("0", 0),
            ("", 300),
            ("abc", 300),
            ("1e2", 1),
            ("0x10", 0),
            ("2147483647", 2147483647),
            ("2147483648", 300),
            ("4294967295", 300),
            ("4294967296", 300),
        ] {
            assert_eq!(bitmap_dimension(Some(value), 300), expected, "{value:?}");
        }
        assert_eq!(bitmap_dimension(None, 150), 150);
    }

    #[test]
    fn context_limits_are_chromiums() {
        assert!(context_can_hold(0, u32::MAX));
        assert!(context_can_hold(32768, 8192));
        assert!(!context_can_hold(32768, 8193));
        assert!(context_can_hold(65535, 4096));
        assert!(!context_can_hold(65536, 1));
    }

    #[test]
    fn released_slots_are_reused_blank() {
        let mut table = CanvasTable::default();
        let first = table.allocate(1, 2);
        let second = table.allocate(3, 4);
        table.release(first);
        table.release(first);
        assert_eq!(table.free, vec![first.index() as u32]);
        let reused = table.allocate(5, 6);
        assert_eq!(reused, first);
        assert_eq!(table.entry_mut(reused).width, 5);
        assert_eq!(table.entry_mut(second).height, 4);
    }

    /// A decoded picture is kept while an element shows it, and no longer.
    #[test]
    fn a_decoded_image_goes_with_the_last_element_that_shows_it() {
        let png = include_bytes!(
            "../../../tests/fidelity/fixtures/canvas-traces-v1/images/opaque-8x6.png"
        );
        let viewport = div_geometry::ViewportMetrics::from_logical_size(80.0, 60.0, 1.0).unwrap();
        let mut engine = Engine::new(viewport).unwrap();
        let root = engine.root();
        let mut images = Vec::new();
        for name in ["one", "two"] {
            let resource = engine.register_image_resource(name, "image/png", name, png.to_vec());
            let image = engine
                .create_native_element(div_dom::ElementTag::Image)
                .unwrap();
            engine
                .set_image_resource(image, resource, Some((8.0, 6.0)))
                .unwrap();
            engine.append_child(root, image).unwrap();
            assert!(engine.canvas_image_source(image).unwrap().image().is_some());
            images.push(image);
        }
        engine.scene().unwrap();
        assert_eq!(engine.canvases.decoded.len(), 2);
        for (left, image) in [(1, images[0]), (0, images[1])] {
            engine.remove(image).unwrap();
            engine.scene().unwrap();
            // The layout just replaced held the removed node until now.
            engine.scene().unwrap();
            assert_eq!(engine.canvases.decoded.len(), left);
        }
    }
}
