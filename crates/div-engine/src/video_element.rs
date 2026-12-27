//! What a `video` element shows: a frame its application made, or its poster.

use crate::{CanvasSource, Engine, EngineError, ImageFile, NodeHandle};
use div_canvas::CanvasImage;
use div_dom::{CanvasFrame, ElementTag, NodeId, ReplacedContent, ReplacedResourceKind};
use div_style::{InvalidationClass, ObjectFit};

/// One picture for a `video` element. It can be made on any thread, and a
/// copy shares the pixels.
#[derive(Clone)]
pub struct VideoPicture {
    frame: CanvasFrame,
    size: (u32, u32),
}

impl VideoPicture {
    /// A picture of `height` rows of `width` pixels, each four bytes: red,
    /// green, blue and alpha in sRGB, not multiplied by alpha. A row starts
    /// `stride` bytes after the one before. `None` for an empty size, one
    /// that is too large, or fewer bytes than it needs.
    pub fn from_rgba(width: u32, height: u32, stride: usize, rgba: &[u8]) -> Option<Self> {
        Some(Self {
            frame: div_paint::video_frame(width, height, stride, rgba)?,
            size: (width, height),
        })
    }

    /// Its width and height in pixels.
    pub fn size(&self) -> (u32, u32) {
        self.size
    }
}

/// The file an element shows until the first picture is there.
#[derive(Clone, Copy)]
pub struct VideoPoster<'a> {
    /// The name of the image.
    pub source: &'a str,
    /// The SHA-256 of its bytes, as hexadecimal digits.
    pub sha256: &'a str,
    /// Its type and natural size.
    pub file: ImageFile,
    /// The encoded image.
    pub bytes: &'a [u8],
}

/// The box of a `video` element without a picture or a poster: 300 by 150
/// CSS pixels, without a ratio, and empty (HTML Standard, "The video
/// element"; the `boxes` of `tests/fidelity/fixtures/video-frames-v1`).
const EMPTY: ReplacedContent = ReplacedContent {
    resource: ReplacedResourceKind::TransparentCanvas,
    intrinsic_width: Some(300.0),
    intrinsic_height: Some(150.0),
    intrinsic_ratio: None,
};

impl Engine {
    /// A new `video` element is an empty box, and fits what it will show into
    /// it, without a style sheet too (HTML Standard, 15.4.1: `object-fit:
    /// contain`).
    pub(crate) fn finish_video_creation(&mut self, handle: NodeHandle) -> Result<(), EngineError> {
        self.set_native_defaults(handle, |style| style.object_fit = ObjectFit::Contain)?;
        let node = self.resolve(handle)?;
        self.document.set_replaced_content(node, Some(EMPTY));
        Ok(())
    }

    fn resolve_video(&self, handle: NodeHandle) -> Result<NodeId, EngineError> {
        let node = self.resolve(handle)?;
        if self.document.node(node).tag != ElementTag::Video {
            return Err(EngineError::InvalidInput("not a video element"));
        }
        Ok(node)
    }

    /// Show `picture` in a `video` element, whose natural size is then the
    /// picture's. Fails for any other element.
    pub fn show_video_picture(
        &mut self,
        handle: NodeHandle,
        picture: &VideoPicture,
    ) -> Result<(), EngineError> {
        let node = self.resolve_video(handle)?;
        let (width, height) = (picture.size.0 as f32, picture.size.1 as f32);
        let shown = self
            .document
            .video_frame(node)
            .and_then(div_paint::video_frame_image)
            .map(|image| (image.width() as u32, image.height() as u32));
        self.document.set_video_frame(node, picture.frame.clone());
        if shown == Some(picture.size) {
            self.mark_dirty(InvalidationClass::Paint);
            return Ok(());
        }
        self.document.set_replaced_content(
            node,
            Some(ReplacedContent {
                resource: ReplacedResourceKind::VideoFrame,
                intrinsic_width: Some(width),
                intrinsic_height: Some(height),
                intrinsic_ratio: Some((width, height)),
            }),
        );
        self.mark_dirty(InvalidationClass::Intrinsic);
        Ok(())
    }

    /// Show a poster in a `video` element in place of a picture, or, with
    /// `None`, nothing. Its natural size is then the poster's, or 300 by 150.
    /// Fails for any other element.
    pub fn show_video_poster(
        &mut self,
        handle: NodeHandle,
        poster: Option<VideoPoster<'_>>,
    ) -> Result<(), EngineError> {
        let node = self.resolve_video(handle)?;
        let content = poster.map(|poster| {
            let id = self.document.register_shown_image(
                poster.source,
                poster.file.mime_type,
                poster.sha256,
                poster.bytes,
            );
            ReplacedContent {
                resource: if poster.file.mime_type == "image/svg+xml" {
                    ReplacedResourceKind::StaticSvg(id)
                } else {
                    ReplacedResourceKind::MediaPoster(id)
                },
                intrinsic_width: poster.file.width,
                intrinsic_height: poster.file.height,
                intrinsic_ratio: poster.file.ratio,
            }
        });
        self.document
            .set_replaced_content(node, Some(content.unwrap_or(EMPTY)));
        self.document.clear_video_frame(node);
        self.mark_dirty(InvalidationClass::Intrinsic);
        Ok(())
    }

    /// A copy of a `video` element shows nothing until it has a picture of
    /// its own: the original's is not in the copy.
    pub(crate) fn finish_video_clone(&mut self, node: NodeId) {
        let data = self.document.node(node);
        if data
            .replaced
            .is_some_and(|content| content.resource == ReplacedResourceKind::VideoFrame)
        {
            self.document.set_replaced_content(node, Some(EMPTY));
        }
    }

    /// A `video` element as the source of a canvas drawing: its picture. One
    /// without a picture draws nothing, also while it shows its poster (HTML
    /// Standard, "check the usability of the image argument"). `None` for any
    /// other element.
    pub(crate) fn video_canvas_source(&self, node: NodeId) -> Option<CanvasSource> {
        if self.document.node(node).tag != ElementTag::Video {
            return None;
        }
        let image = self
            .document
            .video_frame(node)
            .and_then(div_paint::video_frame_image)
            .and_then(CanvasImage::from_bitmap);
        Some(image.map_or(CanvasSource::Empty, CanvasSource::Image))
    }
}
