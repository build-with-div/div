//! The app's icon in the Dock.
//!
//! Windows have no icons on macOS. An app has one, which belongs to its
//! bundle. A program without a bundle, such as one `cargo run` starts, would
//! show the picture every such program has, so it shows its windows' icon.

use super::layer::{image_of, srgb, Pixels};
use crate::WindowIcon;
use objc2::rc::Retained;
use objc2::{msg_send, AnyThread, MainThreadMarker};
use objc2_app_kit::{NSApplication, NSImage};
use objc2_core_foundation::CGSize;
use objc2_core_graphics::{CGImage, CGImageAlphaInfo};
use objc2_foundation::NSBundle;

/// The size of the icon in points. The Dock scales it.
const SIZE: f64 = 128.0;

/// Show `icon` in the Dock, unless the app's bundle has the say.
pub(crate) fn show(icon: &WindowIcon) {
    let Some(mtm) = MainThreadMarker::new() else {
        return;
    };
    if NSBundle::mainBundle().bundleIdentifier().is_some() {
        return;
    }
    if let Some(image) = picture(icon) {
        // SAFETY: an image is what the setter takes.
        unsafe { NSApplication::sharedApplication(mtm).setApplicationIconImage(Some(&image)) };
    }
}

fn picture(icon: &WindowIcon) -> Option<Retained<NSImage>> {
    let (size, pixels) = icon.at(2.0 * SIZE);
    let side = *size as usize;
    let pixels = Pixels {
        width: side,
        height: side,
        stride: side * 4,
        alpha: CGImageAlphaInfo::Last,
        bytes: pixels.clone().into(),
    };
    let image = image_of(pixels, &*srgb()?)?;
    let image: &CGImage = &image;
    // SAFETY: `initWithCGImage:size:` takes these two and returns the image.
    Some(unsafe {
        msg_send![
            NSImage::alloc(),
            initWithCGImage: image,
            size: CGSize::new(SIZE, SIZE),
        ]
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_icon_becomes_a_picture_of_the_docks_size() {
        let icon = WindowIcon::new(vec![(32, vec![0x7f; 32 * 32 * 4])]).unwrap();
        let size = picture(&icon).unwrap().size();
        assert_eq!((size.width, size.height), (SIZE, SIZE));
    }
}
