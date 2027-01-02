//! Popups in windows of their own: a select's list, a picker or a menu may
//! reach past the window that opened it, as far as the menu bar and the Dock.
//!
//! A popup window is a child of its owner: it stays above it, moves and
//! closes with it, and never takes the keyboard, which stays with the page.
//! winit lets every window of its own become the key window when it is
//! pressed, so this module changes that answer for the popups.

use super::layer::LayerPresenter;
use crate::{CursorIcon, PlatformError, PopupFrame, SoftwareFrame};
use objc2::rc::Retained;
use objc2::runtime::{AnyClass, Bool, Imp, Sel};
use objc2::{sel, AnyThread, MainThreadMarker};
use objc2_app_kit::{
    NSCursor, NSScreen, NSTrackingArea, NSTrackingAreaOptions, NSView, NSWindow,
    NSWindowOrderingMode,
};
use objc2_core_foundation::{CGPoint, CGRect, CGSize};
use std::cell::RefCell;
use std::sync::{Arc, OnceLock};
use winit::dpi::{LogicalPosition, LogicalSize, PhysicalPosition, PhysicalSize};
use winit::event_loop::{ActiveEventLoop, OwnedDisplayHandle};
use winit::window::{Window, WindowAttributes, WindowId};

/// One popup's window and what it shows.
pub(crate) struct PopupWindow {
    id: u64,
    pub window: Arc<Window>,
    native: Retained<NSWindow>,
    presenter: LayerPresenter,
    /// Where it is, in logical pixels from the owner's client area.
    pub x: f32,
    pub y: f32,
    /// Where the pointer last was over it, in the owner's logical pixels.
    pub cursor: LogicalPosition<f64>,
    frame: SoftwareFrame,
    /// The owner's scale, at which the frame is drawn.
    scale: f64,
}

fn failed(what: &str) -> PlatformError {
    PlatformError::Window(format!("a popup's window: {what}"))
}

/// The window of `owner` and its content on the screen. Screen coordinates
/// grow upwards here, and count points.
fn content(owner: &Window) -> Option<(Retained<NSWindow>, CGRect)> {
    let view = super::view_of(owner)?;
    let window = view.window()?;
    let content = window.convertRectToScreen(view.convertRect_toView(view.bounds(), None));
    Some((window, content))
}

/// Where popups of `owner` may be, in logical pixels from its client area:
/// left, top, width and height. The menu bar and the Dock are left out.
/// `None` keeps them inside the window.
pub(crate) fn screen_area(owner: &Window, _scale: f64) -> Option<(f32, f32, f32, f32)> {
    if !can_leave_the_keyboard() {
        return None;
    }
    let (window, content) = content(owner)?;
    let mtm = MainThreadMarker::new()?;
    // A window that is off every screen has none of its own.
    let screen = window.screen().or_else(|| NSScreen::mainScreen(mtm))?;
    let area = from_client_area(content, screen.visibleFrame());
    Some((
        area.origin.x as f32,
        area.origin.y as f32,
        area.size.width as f32,
        area.size.height as f32,
    ))
}

/// `area` from the top left corner of `content`, growing downwards. Applied
/// to an area in those coordinates it gives the one on the screen.
fn from_client_area(content: CGRect, area: CGRect) -> CGRect {
    let top = content.origin.y + content.size.height;
    CGRect::new(
        CGPoint::new(
            area.origin.x - content.origin.x,
            top - (area.origin.y + area.size.height),
        ),
        area.size,
    )
}

/// Where a popup at (`x`, `y`) in its owner's client area is on the screen,
/// on whole pixels of the owner.
fn on_screen(content: CGRect, x: f32, y: f32, size: PhysicalSize<u32>, scale: f64) -> CGRect {
    let whole = |value: f32| (f64::from(value) * scale).round() / scale;
    let (width, height) = (
        f64::from(size.width) / scale,
        f64::from(size.height) / scale,
    );
    let top = content.origin.y + content.size.height;
    CGRect::new(
        CGPoint::new(content.origin.x + whole(x), top - whole(y) - height),
        CGSize::new(width, height),
    )
}

fn size_of(frame: &SoftwareFrame) -> PhysicalSize<u32> {
    PhysicalSize::new(frame.width.max(1), frame.height.max(1))
}

/// Show `frames` beside `owner`: move and repaint the popups that stay, open
/// the new ones and close the others.
pub(crate) fn sync(
    popups: &mut Vec<PopupWindow>,
    frames: Vec<PopupFrame>,
    owner: &Window,
    scale: f64,
    event_loop: &ActiveEventLoop,
    _display: &OwnedDisplayHandle,
) -> Result<(), PlatformError> {
    popups.retain(|popup| frames.iter().any(|frame| frame.id == popup.id));
    if frames.is_empty() {
        return Ok(());
    }
    let (native, content) = content(owner).ok_or_else(|| failed("its owner has no view"))?;
    for frame in frames {
        let place = on_screen(content, frame.x, frame.y, size_of(&frame.frame), scale);
        if let Some(popup) = popups.iter_mut().find(|popup| popup.id == frame.id) {
            if popup.native.frame() != place {
                popup.native.setFrame_display(place, false);
            }
            popup.x = frame.x;
            popup.y = frame.y;
            popup.scale = scale;
            popup.frame = frame.frame;
            popup.present()?;
            continue;
        }
        let mut popup = open(event_loop, frame, place, scale)?;
        popup.present()?;
        // SAFETY: `popup` is a new window, so it is no ancestor of its owner.
        // This also shows it, without making it the key window.
        unsafe {
            native.addChildWindow_ordered(&popup.native, NSWindowOrderingMode::Above);
        }
        popups.push(popup);
    }
    Ok(())
}

fn open(
    event_loop: &ActiveEventLoop,
    frame: PopupFrame,
    place: CGRect,
    scale: f64,
) -> Result<PopupWindow, PlatformError> {
    let attributes = WindowAttributes::default()
        .with_title("")
        .with_decorations(false)
        .with_resizable(false)
        .with_active(false)
        .with_visible(false)
        .with_inner_size(LogicalSize::new(place.size.width, place.size.height));
    let window = Arc::new(
        event_loop
            .create_window(attributes)
            .map_err(|error| PlatformError::Window(error.to_string()))?,
    );
    let view = super::view_of(&window).ok_or_else(|| failed("no view"))?;
    let native = view.window().ok_or_else(|| failed("no AppKit window"))?;
    POPUPS.with_borrow_mut(|popups| popups.push(Retained::as_ptr(&native)));
    follow_the_pointer(&view);
    native.setFrame_display(place, false);
    Ok(PopupWindow {
        id: frame.id,
        presenter: LayerPresenter::new(window.clone())?,
        window,
        native,
        x: frame.x,
        y: frame.y,
        cursor: LogicalPosition::new(f64::from(frame.x), f64::from(frame.y)),
        frame: frame.frame,
        scale,
    })
}

thread_local! {
    /// The windows that never take the keyboard, by address.
    static POPUPS: RefCell<Vec<*const NSWindow>> = const { RefCell::new(Vec::new()) };
}

/// What winit's windows answer when AppKit asks whether they may become the
/// key or the main window: yes, as before, unless the window is a popup.
extern "C-unwind" fn may_lead(window: &NSWindow, _question: Sel) -> Bool {
    let popup = POPUPS.with_borrow(|popups| popups.contains(&std::ptr::from_ref(window)));
    Bool::new(!popup)
}

/// Whether winit's windows ask [`may_lead`]. A subclass for the popups alone
/// does not work: AppKit observes values of each window through a subclass it
/// makes itself, and ends the process when the window leaves that.
fn can_leave_the_keyboard() -> bool {
    static REPLACED: OnceLock<bool> = OnceLock::new();
    *REPLACED.get_or_init(|| {
        let Some(class) = AnyClass::get(c"WinitWindow") else {
            return false;
        };
        let questions = [sel!(canBecomeKeyWindow), sel!(canBecomeMainWindow)];
        let own = questions.map(|question| {
            let inherited = class.superclass()?.instance_method(question)?;
            // Changing an inherited method would change every window.
            (class.instance_method(question)).filter(|own| !std::ptr::eq(*own, inherited))
        });
        let [Some(key), Some(main)] = own else {
            return false;
        };
        let answer: extern "C-unwind" fn(&NSWindow, Sel) -> Bool = may_lead;
        for question in [key, main] {
            // SAFETY: both methods take nothing and return a `BOOL`, as this
            // function does, and an `Imp` stands for a method of any kind.
            unsafe { question.set_implementation(std::mem::transmute::<_, Imp>(answer)) };
        }
        true
    })
}

/// Report moves of the pointer over `view`. AppKit reports them by itself
/// only to the key window.
fn follow_the_pointer(view: &NSView) {
    let options = NSTrackingAreaOptions::MouseMoved
        | NSTrackingAreaOptions::ActiveAlways
        | NSTrackingAreaOptions::InVisibleRect;
    // SAFETY: the owner is a view, which has the method for a moved pointer.
    // The view keeps the area, which does not outlive it.
    let area = unsafe {
        NSTrackingArea::initWithRect_options_owner_userInfo(
            NSTrackingArea::alloc(),
            CGRect::ZERO,
            options,
            Some(view),
            None,
        )
    };
    view.addTrackingArea(&area);
}

/// The system's own cursor for `icon`. It has none for a few shapes, such as
/// those of diagonal resizing, and shows its arrow.
fn system_cursor(icon: CursorIcon) -> Retained<NSCursor> {
    match icon {
        CursorIcon::Pointer => NSCursor::pointingHandCursor(),
        CursorIcon::Text => NSCursor::IBeamCursor(),
        CursorIcon::VerticalText => NSCursor::IBeamCursorForVerticalLayout(),
        CursorIcon::NotAllowed | CursorIcon::NoDrop => NSCursor::operationNotAllowedCursor(),
        CursorIcon::ContextMenu => NSCursor::contextualMenuCursor(),
        CursorIcon::Crosshair | CursorIcon::Cell => NSCursor::crosshairCursor(),
        CursorIcon::Alias => NSCursor::dragLinkCursor(),
        CursorIcon::Copy => NSCursor::dragCopyCursor(),
        CursorIcon::Grab => NSCursor::openHandCursor(),
        CursorIcon::Grabbing => NSCursor::closedHandCursor(),
        _ => NSCursor::arrowCursor(),
    }
}

impl PopupWindow {
    /// Show `icon` for the pointer over this window, until it moves again.
    /// winit gives AppKit the cursor of each view, which AppKit shows only over
    /// the key window, and a popup never is that.
    pub(crate) fn show_cursor(&self, icon: CursorIcon) {
        system_cursor(icon).set();
    }

    /// A point of this window, from the owner's client area.
    pub(crate) fn from_owner(
        &self,
        point: PhysicalPosition<f64>,
        scale: f64,
    ) -> PhysicalPosition<f64> {
        // winit counts in pixels of this window's screen, which can be
        // another one than the owner's.
        let point = point.to_logical::<f64>(self.window.scale_factor());
        PhysicalPosition::new(
            (point.x + f64::from(self.x)) * scale,
            (point.y + f64::from(self.y)) * scale,
        )
    }

    /// Show the last frame.
    pub(crate) fn present(&mut self) -> Result<(), PlatformError> {
        if self.frame.width == 0 || self.frame.height == 0 {
            return Ok(());
        }
        self.presenter.present(self.frame.clone(), self.scale)
    }

    pub(crate) fn owns(&self, window: WindowId) -> bool {
        self.window.id() == window
    }
}

impl Drop for PopupWindow {
    /// winit closes the window later, from the event loop. Its owner would
    /// keep it on the screen until then.
    fn drop(&mut self) {
        if let Some(owner) = self.native.parentWindow() {
            owner.removeChildWindow(&self.native);
        }
        self.native.orderOut(None);
        let own = Retained::as_ptr(&self.native);
        POPUPS.with_borrow_mut(|popups| popups.retain(|popup| *popup != own));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_popup_has_a_cursor_of_its_own_for_what_the_pointer_is_over() {
        // AppKit has its cursors only once it runs.
        assert!(objc2_app_kit::NSApplicationLoad());
        let shapes = [
            CursorIcon::Default,
            CursorIcon::Pointer,
            CursorIcon::Text,
            CursorIcon::Grab,
        ]
        .map(system_cursor);
        for (index, shape) in shapes.iter().enumerate() {
            let same = shapes.iter().filter(|other| *other == shape).count();
            assert_eq!(same, 1, "{index}");
        }
    }

    fn rect(x: f64, y: f64, width: f64, height: f64) -> CGRect {
        CGRect::new(CGPoint::new(x, y), CGSize::new(width, height))
    }

    #[test]
    fn the_screen_counts_from_the_owners_top_left_corner() {
        // A window of 300 by 200 points, 100 from the left and with its
        // lower edge 400 above the screen's; the Dock takes 70 points.
        let content = rect(100.0, 400.0, 300.0, 200.0);
        let area = from_client_area(content, rect(0.0, 70.0, 1440.0, 805.0));
        assert_eq!(area, rect(-100.0, -275.0, 1440.0, 805.0));
    }

    #[test]
    fn a_popup_stands_on_whole_pixels_under_its_control() {
        let content = rect(100.0, 400.0, 300.0, 200.0);
        let size = PhysicalSize::new(240, 120);
        // 190 points below the top of a window whose lower edge is at 200.
        let place = on_screen(content, 10.0, 190.0, size, 2.0);
        assert_eq!(place, rect(110.0, 350.0, 120.0, 60.0));
        let place = on_screen(content, 10.2, 190.3, size, 2.0);
        assert_eq!(place, rect(110.0, 349.5, 120.0, 60.0));
    }
}
