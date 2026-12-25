//! Avatar: an image with a fallback shown until the image has loaded.
//!
//! An avatar shows its image only once the image is available and its
//! fallback (initials, an icon) otherwise. In a browser the image's state
//! comes from the `<img>` element's `load` and `error` events. Div has no
//! such events and does not fetch: an application registers an image's
//! bytes with the document first (`Document::register_image_resource`) and
//! the image then exists synchronously. So an image is [`Loaded`] when its
//! resource is known to the document and [`Error`] when it is not.
//!
//! Named gap: bytes that are registered but cannot be decoded count as
//! loaded, because Div reports decoding failures only when it paints; a
//! browser would fire `error` and keep the fallback.
//!
//! [`Loaded`]: ImageLoadingStatus::Loaded
//! [`Error`]: ImageLoadingStatus::Error

use div::typed_style::ImageResourceId;
use div::Element;

/// The `data-slot` of an avatar's image.
pub const IMAGE_SLOT: &str = "avatar-image";
/// The `data-slot` of an avatar's fallback.
pub const FALLBACK_SLOT: &str = "avatar-fallback";

/// Whether an avatar's image can be shown.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ImageLoadingStatus {
    /// The image is available and replaces the fallback.
    Loaded,
    /// The image is not available; the fallback shows.
    Error,
}

/// Make `image` (an `<img>`) show `resource`, and report whether it can.
///
/// A resource the document does not know is the `error` case: the image is
/// not shown.
pub fn attach_image(image: &Element, resource: ImageResourceId) -> ImageLoadingStatus {
    // The only failure here is a resource the document does not hold (or a
    // node that has gone), which is exactly an image that cannot load.
    match image.set_image_resource(resource, None) {
        Ok(()) => ImageLoadingStatus::Loaded,
        Err(_) => ImageLoadingStatus::Error,
    }
}

/// Keep either the avatar's image or its fallback, as the image's status
/// decides: once `root` holds a loaded image, its fallbacks are removed.
/// Returns the status the avatar shows.
pub fn show_image_or_fallback(root: &Element) -> ImageLoadingStatus {
    if descendants_with_slot(root, IMAGE_SLOT).is_empty() {
        return ImageLoadingStatus::Error;
    }
    for fallback in descendants_with_slot(root, FALLBACK_SLOT) {
        fallback.remove().expect("remove the avatar fallback");
    }
    ImageLoadingStatus::Loaded
}

/// The descendants of `root` whose `data-slot` is `slot`, in tree order.
pub fn descendants_with_slot(root: &Element, slot: &str) -> Vec<Element> {
    let mut found = Vec::new();
    let mut child = root.first_child().expect("first child");
    while let Some(node) = child {
        if node
            .get_attribute("data-slot")
            .expect("data-slot")
            .as_deref()
            == Some(slot)
        {
            found.push(node.clone());
        }
        found.extend(descendants_with_slot(&node, slot));
        child = node.next_sibling().expect("next sibling");
    }
    found
}
