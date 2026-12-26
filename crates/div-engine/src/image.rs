//! The picture an `img` element shows.

use crate::{Engine, EngineError, NodeHandle};
use div_dom::{ReplacedContent, ReplacedResourceKind};
use div_style::{ImageResourceId, InvalidationClass};

pub use div_paint::image_decoding::{DecodeRequest, DecodedPicture};
pub use div_paint::image_probe::{probe as probe_image, square_rgba as image_as_icon, ImageFile};

impl Engine {
    /// Whether this is SVG's `image` element.
    pub fn is_svg_image(&self, handle: NodeHandle) -> bool {
        self.resolve(handle).is_ok_and(|node| {
            let data = self.document.node(node);
            data.namespace == div_dom::Namespace::Svg && data.local_name() == Some("image")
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
