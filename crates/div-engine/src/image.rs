//! The picture an `img` element shows.

use crate::{Engine, EngineError, NodeHandle};
use div_dom::{ReplacedContent, ReplacedResourceKind};
use div_style::{ImageResourceId, InvalidationClass};

pub use div_paint::image_probe::{probe as probe_image, square_rgba as image_as_icon, ImageFile};

impl Engine {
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
