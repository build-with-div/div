//! The desktop of a Mac as its user sees it, for tests that open windows.
//!
//! winit needs the main thread, so a second thread plays the user and asks
//! the main thread, which alone may use AppKit, to act. Input is posted to
//! the app's own windows: the pointer does not move and no other app gets
//! any of it.
#![allow(dead_code)]

use objc2::rc::Retained;
use objc2::MainThreadMarker;
use objc2_app_kit::{
    NSApplication, NSEvent, NSEventModifierFlags, NSEventType, NSScreen, NSWindow,
};
use objc2_foundation::{NSPoint, NSProcessInfo, NSString};
use objc2_io_surface::{IOSurfaceLockOptions, IOSurfaceRef};
use objc2_quartz_core::CALayer;
use std::ffi::c_void;

/// A window's number, which other threads may use.
pub type Window = isize;

/// Width, height and the pixels: red, green, blue and alpha.
pub type Picture = (usize, usize, Vec<[u8; 4]>);

#[repr(C)]
struct Queue([u8; 0]);

// libSystem has both, and every program on macOS links it.
extern "C" {
    static _dispatch_main_q: Queue;
    fn dispatch_sync_f(queue: *const Queue, context: *mut c_void, work: extern "C" fn(*mut c_void));
}

/// Do `work` on the main thread and wait for it.
pub fn on_main<T: Send>(work: impl FnOnce(MainThreadMarker) -> T + Send) -> T {
    if let Some(mtm) = MainThreadMarker::new() {
        return work(mtm);
    }
    struct Call<F, T>(Option<F>, Option<T>);
    extern "C" fn run<T, F: FnOnce(MainThreadMarker) -> T>(call: *mut c_void) {
        // SAFETY: `on_main` passes its own `Call` and waits for this.
        let call = unsafe { &mut *call.cast::<Call<F, T>>() };
        let work = call.0.take().unwrap();
        call.1 = Some(work(MainThreadMarker::new().unwrap()));
    }
    fn runner<T, F: FnOnce(MainThreadMarker) -> T>(_: &Call<F, T>) -> extern "C" fn(*mut c_void) {
        run::<T, F>
    }
    let mut call = Call(Some(work), None);
    let run = runner(&call);
    // SAFETY: the queue lives as long as the process, and `call` until `run`
    // has returned.
    unsafe { dispatch_sync_f(&raw const _dispatch_main_q, (&raw mut call).cast(), run) };
    call.1.unwrap()
}

/// Do `work` with the app's window of this number, if it is open.
pub fn with<T: Send>(
    window: Window,
    work: impl FnOnce(&NSWindow, MainThreadMarker) -> T + Send,
) -> Option<T> {
    on_main(|mtm| {
        let native = NSApplication::sharedApplication(mtm).windowWithWindowNumber(window)?;
        Some(work(&native, mtm))
    })
}

/// The visible windows that the app has made.
pub fn windows() -> Vec<Window> {
    on_main(|mtm| {
        let windows = NSApplication::sharedApplication(mtm).windows();
        windows
            .iter()
            // AppKit has windows of its own for input methods, and puts a
            // prefix before the class of a window that it observes.
            .filter(|window| {
                window.isVisible() && window.class().name().to_bytes().ends_with(b"WinitWindow")
            })
            .map(|window| window.windowNumber())
            .collect()
    })
}

pub fn title(window: Window) -> String {
    with(window, |native, _| native.title().to_string()).unwrap_or_default()
}

pub fn parent(window: Window) -> Option<Window> {
    with(window, |native, _| {
        native.parentWindow().map(|parent| parent.windowNumber())
    })
    .flatten()
}

pub fn can_take_the_keyboard(window: Window) -> bool {
    with(window, |native, _| {
        native.canBecomeKeyWindow() || native.canBecomeMainWindow() || native.isKeyWindow()
    })
    .expect("the window")
}

/// The window's content on the screen in physical pixels: left, top, width
/// and height.
pub fn area(window: Window) -> Option<[i32; 4]> {
    with(window, |native, mtm| {
        let main = NSScreen::screens(mtm).firstObject()?.frame();
        let content = native.contentRectForFrameRect(native.frame());
        let scale = native.backingScaleFactor();
        // AppKit counts upwards from the first screen's lower edge.
        let top = main.size.height - content.origin.y - content.size.height;
        let (width, height) = (content.size.width, content.size.height);
        Some([content.origin.x, top, width, height].map(|points| (points * scale).round() as i32))
    })
    .flatten()
}

fn post(mtm: MainThreadMarker, event: Option<Retained<NSEvent>>) {
    let event = event.expect("an event");
    NSApplication::sharedApplication(mtm).postEvent_atStart(&event, false);
}

fn now() -> f64 {
    NSProcessInfo::processInfo().systemUptime()
}

/// Click at a point of the content, in physical pixels, with Control held or
/// not.
pub fn click(window: Window, control: bool, x: i32, y: i32) {
    let held = if control {
        NSEventModifierFlags::Control
    } else {
        NSEventModifierFlags::empty()
    };
    if control {
        key(window, NSEventType::FlagsChanged, held, "", 59);
    }
    with(window, |native, mtm| {
        let scale = native.backingScaleFactor();
        let height = native.contentRectForFrameRect(native.frame()).size.height;
        let at = NSPoint::new(f64::from(x) / scale, height - f64::from(y) / scale);
        for kind in [NSEventType::LeftMouseDown, NSEventType::LeftMouseUp] {
            let event = NSEvent::mouseEventWithType_location_modifierFlags_timestamp_windowNumber_context_eventNumber_clickCount_pressure(
                kind, at, held, now(), window, None, 0, 1, 1.0,
            );
            post(mtm, event);
        }
    })
    .expect("the window to click");
    if control {
        let none = NSEventModifierFlags::empty();
        key(window, NSEventType::FlagsChanged, none, "", 59);
    }
}

fn key(window: Window, kind: NSEventType, held: NSEventModifierFlags, text: &str, code: u16) {
    on_main(|mtm| {
        let text = NSString::from_str(text);
        let event = NSEvent::keyEventWithType_location_modifierFlags_timestamp_windowNumber_context_characters_charactersIgnoringModifiers_isARepeat_keyCode(
            kind, NSPoint::ZERO, held, now(), window, None, &text, &text, false, code,
        );
        post(mtm, event);
    });
}

/// Press and let go a key that types `text` and has the number `code`.
pub fn press(window: Window, text: &str, code: u16) {
    for kind in [NSEventType::KeyDown, NSEventType::KeyUp] {
        key(window, kind, NSEventModifierFlags::empty(), text, code);
    }
}

/// Move the window as its title bar does, by physical pixels.
pub fn move_by(window: Window, x: i32, y: i32) {
    with(window, |native, _| {
        let (scale, at) = (native.backingScaleFactor(), native.frame().origin);
        native.setFrameOrigin(NSPoint::new(
            at.x + f64::from(x) / scale,
            at.y - f64::from(y) / scale,
        ));
    })
    .expect("the window to move");
}

/// As the button in the title bar does.
pub fn close(window: Window) {
    with(window, |native, _| native.performClose(None)).expect("the window to close");
}

/// Whether this Mac is a virtual machine. Its graphics card is a virtual one,
/// and Div draws windows there with the processor.
pub fn is_virtual() -> bool {
    let found = std::process::Command::new("/usr/sbin/sysctl")
        .args(["-n", "kern.hv_vmm_present"])
        .output()
        .unwrap();
    String::from_utf8(found.stdout).unwrap().trim() == "1"
}

pub fn shows_a_frame(window: Window) -> bool {
    !frame(window).2.is_empty()
}

/// The software frame that `window` shows, put together from its tiles. It is
/// empty for a window that Metal draws.
pub fn frame(window: Window) -> Picture {
    fn tiles(layer: &CALayer) -> Vec<Retained<CALayer>> {
        // SAFETY: the layers belong to a window that stays open meanwhile.
        unsafe { layer.sublayers() }.map_or_else(Vec::new, |layers| layers.to_vec())
    }
    with(window, |native, _| {
        let scale = native.backingScaleFactor();
        let root = native.contentView().and_then(|view| view.layer());
        let holder = root.and_then(|root| tiles(&root).into_iter().next());
        let Some(holder) = holder else {
            return (0, 0, Vec::new());
        };
        let pixels = |points: f64| (points * scale).round() as usize;
        let size = holder.frame().size;
        let (width, height) = (pixels(size.width), pixels(size.height));
        let mut picture = vec![[0; 4]; width * height];
        let mut found = false;
        for tile in tiles(&holder) {
            let place = tile.frame();
            let (left, top) = (pixels(place.origin.x), pixels(place.origin.y));
            // SAFETY: as above.
            let Some(contents) = (unsafe { tile.contents() }) else {
                continue;
            };
            found = true;
            // SAFETY: Div gives its tiles surfaces only.
            let surface = unsafe { &*Retained::as_ptr(&contents).cast::<IOSurfaceRef>() };
            let options = IOSurfaceLockOptions::ReadOnly;
            // SAFETY: a null seed is not written, and the pixels are read
            // while the surface is locked.
            unsafe {
                assert_eq!(surface.lock(options, std::ptr::null_mut()), 0);
                let base = surface.base_address().cast::<u8>().as_ptr();
                for y in 0..surface.height() {
                    let row = base.add(y * surface.bytes_per_row());
                    let row = std::slice::from_raw_parts(row, surface.width() * 4);
                    let out = &mut picture[(top + y) * width + left..][..surface.width()];
                    for (out, bgra) in out.iter_mut().zip(row.chunks_exact(4)) {
                        *out = [bgra[2], bgra[1], bgra[0], bgra[3]];
                    }
                }
                surface.unlock(options, std::ptr::null_mut());
            }
        }
        if found {
            (width, height, picture)
        } else {
            (0, 0, Vec::new())
        }
    })
    .unwrap_or_default()
}

/// What the window server has on the screen for `window`, without what is
/// above it, in sRGB. macOS gives a program pictures of its own windows
/// without asking the user. `None` where the system has no such call.
pub fn on_screen(window: Window) -> Option<Picture> {
    use objc2_core_foundation::{CGPoint, CGRect, CGSize};
    use objc2_core_graphics::{
        kCGColorSpaceSRGB, CGBitmapContextCreate, CGColorSpace, CGContext, CGImage,
        CGImageAlphaInfo,
    };
    use std::ffi::{c_char, CStr};
    extern "C" {
        fn dlsym(library: *mut c_void, name: *const c_char) -> *mut c_void;
    }
    type Capture = unsafe extern "C" fn(CGRect, u32, u32, u32) -> *mut CGImage;
    /// `RTLD_DEFAULT`
    const ANYWHERE: *mut c_void = -2_isize as *mut c_void;
    let name: &CStr = c"CGWindowListCreateImage";
    // SAFETY: the name is a C string. The symbol, where it still exists, is
    // the function of Core Graphics that Apple documents with these
    // parameters; the empty rect is `CGRectNull`, the window's own bounds.
    let image = unsafe {
        let capture = dlsym(ANYWHERE, name.as_ptr());
        if capture.is_null() {
            return None;
        }
        let capture: Capture = std::mem::transmute(capture);
        let bounds = CGRect::new(
            CGPoint::new(f64::INFINITY, f64::INFINITY),
            CGSize::new(0.0, 0.0),
        );
        // This window alone, without its shadow, in physical pixels.
        let image = capture(bounds, 1 << 3, window as u32, 1 << 0 | 1 << 3);
        objc2_core_foundation::CFRetained::from_raw(std::ptr::NonNull::new(image)?)
    };
    let (width, height) = (CGImage::width(Some(&image)), CGImage::height(Some(&image)));
    let mut pixels = vec![[0_u8; 4]; width * height];
    // SAFETY: the context writes to `pixels`, which has a place for each of
    // its pixels and outlives it.
    unsafe {
        let colors = CGColorSpace::with_name(Some(kCGColorSpaceSRGB))?;
        let context = CGBitmapContextCreate(
            pixels.as_mut_ptr().cast(),
            width,
            height,
            8,
            width * 4,
            Some(&colors),
            CGImageAlphaInfo::PremultipliedLast.0,
        )?;
        let whole = CGRect::new(
            CGPoint::new(0.0, 0.0),
            CGSize::new(width as f64, height as f64),
        );
        CGContext::draw_image(Some(&context), whole, Some(&image));
    }
    Some((width, height, pixels))
}
