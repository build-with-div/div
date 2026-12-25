//! Avatar: an image with a fallback shown until the image has loaded.
//!
//! The image is an `<img>` with a `src`, which loads in the background. The
//! fallback (initials, an icon) shows while it loads and stays when it cannot
//! be loaded; the image takes its place on `load`. An image that is there at
//! once, from [`div::Image`] or a cache, shows without the fallback in
//! between. A new `src` starts over.
//!
//! What does not show stays in the tree with `display: none`, so it also
//! leaves the accessibility tree.

use div::{Element, Error};

use super::roving_focus::listen;
use super::timer::after;
use crate::css::set;

/// The `data-slot` of an avatar, which holds the image and the fallback.
pub const AVATAR_SLOT: &str = "avatar";
/// The `data-slot` of an avatar's image.
pub const IMAGE_SLOT: &str = "avatar-image";
/// The `data-slot` of an avatar's fallback.
pub const FALLBACK_SLOT: &str = "avatar-fallback";
/// On a fallback whose delay has not passed.
const WAITING: &str = "data-waiting";

/// How far an avatar's image is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ImageLoadingStatus {
    /// It has no source.
    Idle,
    /// It loads, and the fallback shows.
    Loading,
    /// It is there and replaces the fallback.
    Loaded,
    /// It cannot be loaded, and the fallback shows.
    Error,
}

/// How far `image`, an `<img>`, is.
pub fn loading_status(image: &Element) -> Result<ImageLoadingStatus, Error> {
    Ok(if image.get_attribute("src")?.is_none() {
        ImageLoadingStatus::Idle
    } else if !image.complete()? {
        ImageLoadingStatus::Loading
    } else if image.natural_width()? > 0 {
        ImageLoadingStatus::Loaded
    } else {
        ImageLoadingStatus::Error
    })
}

/// Keep the avatar `image` is in up to date with its `load` and `error`
/// events, for as long as the component that calls this is there.
pub fn follow_image(image: &Element) {
    for event in ["load", "error"] {
        let weak = image.downgrade();
        listen(image, event, move |_| {
            if let Some(image) = weak.upgrade() {
                show_part(&image);
            }
        });
    }
}

/// Hold `fallback` back for `delay_ms` after the first moment it could show,
/// so that an image that loads quickly comes without a flash of it.
pub fn delay_fallback(fallback: &Element, delay_ms: f64) {
    fallback
        .set_attribute(WAITING, "")
        .expect("mark the fallback");
    let weak = fallback.downgrade();
    let timer = after(delay_ms, move || {
        if let Some(fallback) = weak.upgrade() {
            fallback
                .remove_attribute(WAITING)
                .expect("unmark the fallback");
            show_part(&fallback);
        }
    });
    div::prelude::on_cleanup(move || timer.cancel());
}

/// Show the right parts of the avatar that `part` is in, if it is in one.
pub fn show_part(part: &Element) {
    let mut root = part.parent().expect("the parent");
    while let Some(element) = root {
        if slot_of(&element).as_deref() == Some(AVATAR_SLOT) {
            show_image_or_fallback(&element);
            return;
        }
        root = element.parent().expect("the parent");
    }
}

/// Show either the image in `root` or its fallback, as the image's status
/// decides, and report that status.
pub fn show_image_or_fallback(root: &Element) -> ImageLoadingStatus {
    let mut status = ImageLoadingStatus::Idle;
    for image in descendants_with_slot(root, IMAGE_SLOT) {
        status = loading_status(&image).expect("the image's status");
        // Preflight makes images blocks.
        let display = match status {
            ImageLoadingStatus::Loaded => "block",
            _ => "none",
        };
        set(&image, &[("display", display)]);
    }
    for fallback in descendants_with_slot(root, FALLBACK_SLOT) {
        let waits = fallback.get_attribute(WAITING).expect("the mark").is_some();
        let display = match status {
            ImageLoadingStatus::Loaded => "none",
            _ if waits => "none",
            _ => "flex",
        };
        set(&fallback, &[("display", display)]);
    }
    status
}

fn slot_of(element: &Element) -> Option<String> {
    element.get_attribute("data-slot").expect("data-slot")
}

/// The descendants of `root` whose `data-slot` is `slot`, in tree order.
pub fn descendants_with_slot(root: &Element, slot: &str) -> Vec<Element> {
    let mut found = Vec::new();
    let mut child = root.first_child().expect("first child");
    while let Some(node) = child {
        if slot_of(&node).as_deref() == Some(slot) {
            found.push(node.clone());
        }
        found.extend(descendants_with_slot(&node, slot));
        child = node.next_sibling().expect("next sibling");
    }
    found
}
