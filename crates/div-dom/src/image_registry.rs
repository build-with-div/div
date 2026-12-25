//! The encoded images of a document, by [`ImageResourceId`].

use crate::tree::{EncodedImageResource, ReplacedContent, ReplacedResourceKind};
use div_style::ImageResourceId;
use std::collections::HashMap;

/// An image that was registered for good, for a style or a component that
/// holds its identifier, stays. One registered for the elements that show it
/// goes with the last of them.
#[derive(Clone, Default)]
pub(crate) struct ImageRegistry {
    images: HashMap<u32, StoredImage>,
    /// The identifier of a source name and content hash.
    ids: HashMap<(String, String), u32>,
    /// The images that also have the identifier of a URL.
    named: HashMap<u32, u32>,
    /// An identifier never names a second image, so what still holds the one
    /// of a dropped image finds nothing, and not another picture.
    next: u32,
}

#[derive(Clone)]
struct StoredImage {
    resource: EncodedImageResource,
    for_good: bool,
    /// The nodes that show it.
    shown_by: usize,
}

impl ImageRegistry {
    pub(crate) fn register(
        &mut self,
        source: String,
        mime_type: impl Into<String>,
        sha256: String,
        bytes: impl Into<Vec<u8>>,
        for_good: bool,
    ) -> ImageResourceId {
        let key = (source, sha256);
        if let Some(&id) = self.ids.get(&key) {
            self.stored(id).for_good |= for_good;
            return ImageResourceId::new(id);
        }
        let id = self.next;
        self.next = id.checked_add(1).expect("an identifier for the image");
        let resource = EncodedImageResource {
            source: key.0.clone(),
            mime_type: mime_type.into(),
            sha256: key.1.clone(),
            bytes: bytes.into(),
        };
        self.ids.insert(key, id);
        self.images.insert(
            id,
            StoredImage {
                resource,
                for_good,
                shown_by: 0,
            },
        );
        ImageResourceId::new(id)
    }

    fn stored(&mut self, id: u32) -> &mut StoredImage {
        self.images.get_mut(&id).expect("a listed image is stored")
    }

    #[inline]
    pub(crate) fn get(&self, id: ImageResourceId) -> Option<&EncodedImageResource> {
        let id = self.named.get(&id.0).unwrap_or(&id.0);
        self.images.get(id).map(|image| &image.resource)
    }

    /// Let `name`, the identifier of a URL, stand for the image `id` too.
    pub(crate) fn name(&mut self, name: ImageResourceId, id: ImageResourceId) {
        self.named.insert(name.0, id.0);
    }

    pub(crate) fn len(&self) -> usize {
        self.images.len()
    }

    pub(crate) fn shows_content(&self, sha256: &str) -> bool {
        self.images
            .values()
            .any(|image| image.shown_by > 0 && image.resource.sha256 == sha256)
    }

    /// One more node shows `content`.
    pub(crate) fn shown(&mut self, content: Option<ReplacedContent>) {
        let id = content.and_then(image_of);
        if let Some(image) = id.and_then(|id| self.images.get_mut(&id.0)) {
            image.shown_by += 1;
        }
    }

    /// One node less shows `content`.
    pub(crate) fn hidden(&mut self, content: Option<ReplacedContent>) {
        let Some(id) = content.and_then(image_of) else {
            return;
        };
        if let Some(image) = self.images.get_mut(&id.0) {
            image.shown_by = image.shown_by.saturating_sub(1);
            if image.for_good || image.shown_by > 0 {
                return;
            }
        }
        if let Some(StoredImage { resource, .. }) = self.images.remove(&id.0) {
            self.ids.remove(&(resource.source, resource.sha256));
        }
    }
}

fn image_of(content: ReplacedContent) -> Option<ImageResourceId> {
    match content.resource {
        ReplacedResourceKind::Image(id)
        | ReplacedResourceKind::StaticSvg(id)
        | ReplacedResourceKind::MediaPoster(id)
        | ReplacedResourceKind::PackagedDocument(id) => Some(id),
        ReplacedResourceKind::TransparentCanvas
        | ReplacedResourceKind::Canvas(_)
        | ReplacedResourceKind::InlineSvg
        | ReplacedResourceKind::MissingImage
        | ReplacedResourceKind::BrokenImageIcon => None,
    }
}

#[cfg(test)]
mod tests {
    use crate::{Document, ElementTag, ReplacedContent, ReplacedResourceKind};
    use div_style::ImageResourceId;

    fn picture(id: ImageResourceId) -> Option<ReplacedContent> {
        Some(ReplacedContent {
            resource: ReplacedResourceKind::Image(id),
            intrinsic_width: Some(1.0),
            intrinsic_height: Some(1.0),
            intrinsic_ratio: Some((1.0, 1.0)),
        })
    }

    #[test]
    fn a_shown_image_goes_with_the_last_node_that_shows_it() {
        let mut doc = Document::new();
        let [a, b, copy] = [(); 3].map(|()| doc.create_node(ElementTag::Image));
        let first = doc.register_shown_image("first", "image/png", "1", [1]);
        doc.set_replaced_content(a, picture(first));
        doc.set_replaced_content(b, picture(first));
        // Showing the same image again is no change.
        assert_eq!(
            doc.register_shown_image("first", "image/png", "1", [1]),
            first
        );
        doc.set_replaced_content(a, picture(first));
        let data = doc.node(b).clone();
        doc.install_copied_node(copy, data);

        doc.set_replaced_content(a, None);
        doc.set_replaced_content(b, None);
        assert!(doc.image_resource(first).is_some());
        assert!(doc.release_detached_node(copy));
        assert!(doc.image_resource(first).is_none());
        assert_eq!(doc.image_resource_count(), 0);

        // The identifier does not come back for another image, or this one.
        let again = doc.register_shown_image("first", "image/png", "1", [1]);
        assert_ne!(again, first);
    }

    #[test]
    fn an_image_registered_for_good_stays() {
        let mut doc = Document::new();
        let node = doc.create_node(ElementTag::Image);
        let shown = doc.register_shown_image("logo", "image/png", "1", [1]);
        doc.set_replaced_content(node, picture(shown));
        // A style takes the identifier while the element shows the image.
        let style = doc.register_image_resource("logo", "image/png", "1", [1]);
        assert_eq!(style, shown);
        doc.set_replaced_content(node, None);
        assert_eq!(doc.image_resource(style).unwrap().bytes, [1]);
    }

    #[test]
    fn a_zoom_change_keeps_the_images() {
        let mut doc = Document::new();
        let node = doc.create_node(ElementTag::Image);
        let shown = doc.register_shown_image("logo", "image/png", "1", [1]);
        doc.set_replaced_content(node, picture(shown));
        for zoom in [2.0, 1.0] {
            doc.set_zoom(doc.raster_configuration(), zoom);
            assert!(doc.image_resource(shown).is_some());
        }
        doc.set_replaced_content(node, None);
        assert!(doc.image_resource(shown).is_none());
    }
}
