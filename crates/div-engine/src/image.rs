//! The picture an `img` element shows.

use crate::{Engine, EngineError, NodeHandle, SceneRect};
use div_dom::{ReplacedContent, ReplacedResourceKind};
use div_style::{ImageResourceId, InvalidationClass, Overflow};

pub use div_paint::image_decoding::{DecodeRequest, DecodedPicture};
pub use div_paint::image_probe::{probe as probe_image, square_rgba as image_as_icon, ImageFile};

/// The sides of a rectangle in the window, in CSS pixels.
#[derive(Clone, Copy)]
struct Edges {
    left: f32,
    top: f32,
    right: f32,
    bottom: f32,
}

impl Edges {
    fn of(rect: SceneRect) -> Self {
        Self {
            left: rect.x,
            top: rect.y,
            right: rect.x + rect.width,
            bottom: rect.y + rect.height,
        }
    }

    fn within(self, other: &Self) -> Self {
        Self {
            left: self.left.max(other.left),
            top: self.top.max(other.top),
            right: self.right.min(other.right),
            bottom: self.bottom.min(other.bottom),
        }
    }
}

impl Engine {
    /// Whether this is SVG's `image` element.
    pub fn is_svg_image(&self, handle: NodeHandle) -> bool {
        self.resolve(handle).is_ok_and(|node| {
            let data = self.document.node(node);
            data.namespace == div_dom::Namespace::Svg && data.local_name() == Some("image")
        })
    }

    /// What `sizes`, `media` and the densities of a `srcset` are read with:
    /// the window's size and scale, and the other answers to media queries.
    pub fn image_environment(&self) -> div_style::media_query::MediaValues {
        self.media_values()
    }

    /// Whether each element's box is in what can be seen of the page, with the
    /// window and every scroller around the element made larger on each side
    /// by `margin`, a horizontal and a vertical length in CSS pixels. A box
    /// that only touches the edge counts when it has no area. An element
    /// without a box is not near anything.
    pub fn near_view(
        &mut self,
        handles: &[NodeHandle],
        margin: (f32, f32),
    ) -> Result<Vec<bool>, EngineError> {
        // Once, and not with each `bounds`: an update that has nothing to do
        // still looks at every image that is not there yet.
        self.update()?;
        let mut views = std::collections::HashMap::new();
        let mut near = Vec::with_capacity(handles.len());
        for &handle in handles {
            let node = self.resolve(handle)?;
            let bounds = self
                .node_bounds(node)
                .filter(|_| self.node_is_connected(node));
            let Some(bounds) = bounds.map(|bounds| self.css_rect(bounds)) else {
                near.push(false);
                continue;
            };
            let has_area = bounds.width > 0.0 && bounds.height > 0.0;
            let mut seen = Edges::of(bounds);
            near.push(
                div_layout::containing_blocks_in(&self.document, node).all(|block| {
                    let view = views
                        .entry(block)
                        .or_insert_with(|| self.view_through(block, margin));
                    if let Some(view) = view {
                        seen = seen.within(view);
                    }
                    let (width, height) = (seen.right - seen.left, seen.bottom - seen.top);
                    width > 0.0 && height > 0.0 || !has_area && width >= 0.0 && height >= 0.0
                }),
            );
        }
        Ok(near)
    }

    /// The width of each element's content box in CSS pixels, before
    /// transforms, or `None` for one without a box.
    pub fn content_widths(
        &mut self,
        handles: &[NodeHandle],
    ) -> Result<Vec<Option<f64>>, EngineError> {
        self.update()?;
        let mut widths = Vec::with_capacity(handles.len());
        for &handle in handles {
            let node = self.resolve(handle)?;
            let has_box = self.node_is_connected(node) && self.node_bounds(node).is_some();
            widths.push(
                has_box
                    .then(|| f64::from(self.retained_resize_observation(node).content_rect.width)),
            );
        }
        Ok(widths)
    }

    /// The part of the window in which `node` shows its content, if it clips
    /// that: `margin` makes it larger where the content scrolls.
    fn view_through(&self, node: div_dom::NodeId, margin: (f32, f32)) -> Option<Edges> {
        let style = &self.document.node(node).style;
        let clips = (
            style.overflow_x == Overflow::Clip,
            style.overflow_y == Overflow::Clip,
        );
        if node == self.document.root() || style.is_scroll_container() {
            let (_, port) = self.scrollport(node)?;
            let port = Edges::of(port);
            return Some(Edges {
                left: port.left - margin.0,
                top: port.top - margin.1,
                right: port.right + margin.0,
                bottom: port.bottom + margin.1,
            });
        }
        if !clips.0 && !clips.1 {
            return None;
        }
        let area = Edges::of(self.css_rect(self.node_bounds(node)?));
        let beyond = style.overflow_clip_margin;
        let axis = |clips: bool, start: f32, end: f32| {
            if clips {
                (start - beyond, end + beyond)
            } else {
                (f32::NEG_INFINITY, f32::INFINITY)
            }
        };
        let (left, right) = axis(clips.0, area.left, area.right);
        let (top, bottom) = axis(clips.1, area.top, area.bottom);
        Some(Edges {
            left,
            top,
            right,
            bottom,
        })
    }

    /// The source name of the image this element shows.
    pub fn image_source(&self, handle: NodeHandle) -> Option<&str> {
        let node = self.resolve(handle).ok()?;
        match self.document.node(node).replaced?.resource {
            ReplacedResourceKind::Image(id) | ReplacedResourceKind::StaticSvg(id) => self
                .document
                .image_resource(id)
                .map(|image| image.source.as_str()),
            _ => None,
        }
    }

    /// Show the image `source` names, or one with the same name and content
    /// that the document has. The document keeps a copy of its bytes for as
    /// long as an element shows it.
    pub fn show_image_file(
        &mut self,
        handle: NodeHandle,
        source: &str,
        sha256: &str,
        file: ImageFile,
        bytes: &[u8],
    ) -> Result<(), EngineError> {
        self.resolve(handle)?;
        let resource = self
            .document
            .register_shown_image(source, file.mime_type, sha256, bytes);
        self.restart_image(handle, resource);
        self.show_image(handle, Some((resource, file)))
    }

    /// Show a registered image with the natural size its file states, or
    /// show none.
    pub fn show_image(
        &mut self,
        handle: NodeHandle,
        image: Option<(ImageResourceId, ImageFile)>,
    ) -> Result<(), EngineError> {
        let node = self.resolve(handle)?;
        if let Some((resource, _)) = image {
            if self.document.image_resource(resource).is_none() {
                return Err(EngineError::UnknownResource);
            }
        }
        self.end_image_fallback(handle)?;
        self.release_canvas_slot(node);
        self.document.set_replaced_content(
            node,
            image.map(|(resource, file)| ReplacedContent {
                resource: if file.mime_type == "image/svg+xml" {
                    ReplacedResourceKind::StaticSvg(resource)
                } else {
                    ReplacedResourceKind::Image(resource)
                },
                intrinsic_width: file.width,
                intrinsic_height: file.height,
                intrinsic_ratio: file.ratio,
            }),
        );
        self.mark_dirty(InvalidationClass::Intrinsic);
        Ok(())
    }
}
