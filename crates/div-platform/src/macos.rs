//! What the desktop runtime needs from macOS and winit does not offer.
//!
//! winit owns the application object, the windows and the event loop here as
//! on the other systems. These modules put a frame on a window's layer and
//! reach the pasteboard, the file panels, the menu bar and the appearance
//! settings, through the `objc2` bindings of the public AppKit, Core
//! Animation and Core Graphics interfaces.

pub(crate) mod caret;
pub(crate) mod clipboard;
#[cfg(feature = "dialog")]
pub(crate) mod dialog;
pub(crate) mod fullscreen;
pub(crate) mod icon;
pub(crate) mod inserted_text;
pub(crate) mod layer;
pub(crate) mod menu;
pub(crate) mod menu_keys;
pub(crate) mod open_requests;
pub(crate) mod popup_windows;
pub(crate) mod preferences;
pub(crate) mod quit;

use objc2::rc::Retained;
use objc2::MainThreadMarker;
use objc2_app_kit::{NSApplication, NSEvent, NSView, NSWindow};
use raw_window_handle::{AppKitWindowHandle, HasWindowHandle, RawWindowHandle};
use winit::dpi::LogicalPosition;
use winit::window::Window;

/// The view behind a window handle, or `None` off the main thread.
fn view_of_handle(handle: &AppKitWindowHandle) -> Option<Retained<NSView>> {
    MainThreadMarker::new()?;
    // SAFETY: an AppKit handle's `ns_view` points to the `NSView` of a live
    // window, and this is the main thread, the only one that may use it.
    unsafe { Retained::retain(handle.ns_view.cast::<NSView>().as_ptr()) }
}

/// The content view of `window`, whose origin is its top left corner.
pub(crate) fn view_of(window: &Window) -> Option<Retained<NSView>> {
    match window.window_handle().ok()?.as_raw() {
        RawWindowHandle::AppKit(handle) => view_of_handle(&handle),
        _ => None,
    }
}

/// The number the window server knows a window by. Unlike a pointer it can
/// go to another thread and outlive the window.
pub(crate) fn window_number(handle: &AppKitWindowHandle) -> Option<isize> {
    let number = view_of_handle(handle)?.window()?.windowNumber();
    // A window that has no window device yet has no number either.
    (number > 0).then_some(number)
}

/// The open window with this number.
#[cfg_attr(not(feature = "dialog"), allow(dead_code))]
pub(crate) fn window_with_number(
    number: isize,
    mtm: MainThreadMarker,
) -> Option<Retained<NSWindow>> {
    NSApplication::sharedApplication(mtm).windowWithWindowNumber(number)
}

/// Where the cursor is over `window` now, in logical pixels from the top
/// left corner of its content, also while no event tells it.
pub(crate) fn cursor_position(window: &Window) -> Option<LogicalPosition<f64>> {
    let view = view_of(window)?;
    let in_window = view.window()?.mouseLocationOutsideOfEventStream();
    // Window coordinates grow upwards; the view's own grow downwards.
    let point = view.convertPoint_fromView(in_window, None);
    Some(LogicalPosition::new(point.x, point.y))
}

/// Whether `window` is as wide or as high as the part of its screen that
/// windows may use. AppKit calls every window at its largest size zoomed, also
/// a small one whose limit it has just reached.
pub(crate) fn fills_its_screen(window: &Window) -> bool {
    let Some(native) = view_of(window).and_then(|view| view.window()) else {
        return false;
    };
    let Some(screen) = native.screen() else {
        return false;
    };
    let (own, room) = (native.frame().size, screen.visibleFrame().size);
    own.width >= room.width || own.height >= room.height
}

/// The longest time between the presses of a double click, in milliseconds,
/// from the user's mouse settings.
pub(crate) fn double_click_ms() -> u32 {
    // The conversion saturates, and a setting that is not a number is zero.
    (NSEvent::doubleClickInterval() * 1000.0).round() as u32
}
