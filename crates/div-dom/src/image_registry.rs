//! The encoded images of a document, by [`ImageResourceId`].

use crate::tree::{Document, EncodedImageResource, ReplacedContent, ReplacedResourceKind};
use div_style::ImageResourceId;
use std::collections::HashMap;

/// An image that was registered for good, for a style or a component that
/// holds its identifier, stays. One registered for the elements that show it
/// goes with the last of them, and one a URL in CSS names with that name.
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
    /// The frame an animated image shows, where it is not the first.
    frames: HashMap<u32, usize>,
    /// Large pictures are decoded in the background.
    decodes_later: bool,
    /// See `Document::let_go_style_images`.
    pub(crate) let_go: (usize, usize),
}

#[derive(Clone)]
struct StoredImage {
    resource: EncodedImageResource,
    for_good: bool,
    /// The nodes that show it and the URLs that name it.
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

    /// Let `name`, the identifier of a URL, stand for the image `id` too. The
    /// name keeps the image as a node that shows it does.
    pub(crate) fn name(&mut self, name: ImageResourceId, id: ImageResourceId) {
        // The new image counts first: it can be the one named now.
        if let Some(image) = self.images.get_mut(&id.0) {
            image.shown_by += 1;
        }
        if let Some(previous) = self.named.insert(name.0, id.0) {
            self.let_go(previous);
        }
    }

    /// `name` stands for no image any more.
    pub(crate) fn unname(&mut self, name: ImageResourceId) {
        if let Some(id) = self.named.remove(&name.0) {
            self.let_go(id);
        }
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
        if let Some(id) = content.and_then(image_of) {
            self.let_go(id.0);
        }
    }

    /// One node or name less has the image `id`.
    fn let_go(&mut self, id: u32) {
        if let Some(image) = self.images.get_mut(&id) {
            image.shown_by = image.shown_by.saturating_sub(1);
            if image.for_good || image.shown_by > 0 {
                return;
            }
        }
        self.frames.remove(&id);
        if let Some(StoredImage { resource, .. }) = self.images.remove(&id) {
            self.ids.remove(&(resource.source, resource.sha256));
        }
    }
}

impl Document {
    /// The identifier an image was registered with, for one that also has
    /// that of a URL.
    pub fn registered_image(&self, id: ImageResourceId) -> ImageResourceId {
        let registry = &self.image_resources;
        ImageResourceId::new(*registry.named.get(&id.0).unwrap_or(&id.0))
    }

    /// The frame an animated image shows now, counted from 0.
    pub fn image_frame(&self, id: ImageResourceId) -> usize {
        let id = self.registered_image(id);
        self.image_resources.frames.get(&id.0).copied().unwrap_or(0)
    }

    pub fn set_image_frame(&mut self, id: ImageResourceId, frame: usize) {
        let id = self.registered_image(id);
        if frame == 0 || !self.image_resources.images.contains_key(&id.0) {
            self.image_resources.frames.remove(&id.0);
        } else {
            self.image_resources.frames.insert(id.0, frame);
        }
    }

    /// Whether `node` shows the image `id` and nothing else does.
    pub fn alone_shows_image(&self, node: crate::NodeId, id: ImageResourceId) -> bool {
        let shown = self.node(node).replaced.and_then(image_of);
        shown == Some(id)
            && self
                .image_resources
                .images
                .get(&id.0)
                .is_some_and(|image| !image.for_good && image.shown_by == 1)
    }

    /// Whether a paint leaves out large pictures nobody has decoded yet, for
    /// a host that decodes them in the background and paints again.
    pub fn decodes_images_later(&self) -> bool {
        self.image_resources.decodes_later
    }

    pub fn set_decodes_images_later(&mut self, later: bool) {
        self.image_resources.decodes_later = later;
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
        | ReplacedResourceKind::VideoFrame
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
    fn a_named_image_goes_with_its_last_name() {
        let mut doc = Document::new();
        let [first, second] = [1, 2].map(|name| ImageResourceId::new(1 << 31 | name));
        let picture_one = doc.register_shown_image("one", "image/png", "1", [1]);
        doc.name_image_resource(first, picture_one);
        doc.name_image_resource(second, picture_one);
        doc.name_image_resource(second, picture_one);
        doc.unname_image_resource(first);
        assert!(doc.image_resource(first).is_none());
        assert_eq!(doc.image_resource(second).unwrap().bytes, [1]);
        let node = doc.create_node(ElementTag::Image);
        doc.set_replaced_content(node, picture(picture_one));
        doc.unname_image_resource(second);
        assert!(doc.image_resource(picture_one).is_some());
        doc.set_replaced_content(node, None);
        assert_eq!(doc.image_resource_count(), 0);

        // One the application registered stays without a name.
        let kept = doc.register_image_resource("two", "image/png", "2", [2]);
        doc.name_image_resource(first, kept);
        doc.unname_image_resource(first);
        assert!(doc.image_resource(kept).is_some());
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
