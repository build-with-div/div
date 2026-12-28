//! Popups stay inside their window on macOS.
//!
//! A popup in a window of its own must not take the keyboard from its owner,
//! and every borderless window winit makes here can become the key window
//! when it is pressed. So the runtime reports no screen area, and the
//! application keeps drawing its popups inside the window.

use crate::{PlatformError, PopupFrame};
use std::convert::Infallible;
use winit::dpi::{LogicalPosition, PhysicalPosition};
use winit::event_loop::{ActiveEventLoop, OwnedDisplayHandle};
use winit::window::{Window, WindowId};

/// Has the shape of the other systems' popup windows; there is never one.
pub(crate) struct PopupWindow {
    pub window: Window,
    pub x: f32,
    pub y: f32,
    pub cursor: LogicalPosition<f64>,
    never: Infallible,
}

impl PopupWindow {
    pub(crate) fn from_owner(
        &self,
        _position: PhysicalPosition<f64>,
        _scale: f64,
    ) -> PhysicalPosition<f64> {
        match self.never {}
    }

    pub(crate) fn present(&mut self) -> Result<(), PlatformError> {
        match self.never {}
    }

    pub(crate) fn owns(&self, _window: WindowId) -> bool {
        match self.never {}
    }
}

/// No popup may leave its window.
pub(crate) fn screen_area(_owner: &Window, _scale: f64) -> Option<(f32, f32, f32, f32)> {
    None
}

/// An application that was given no screen area has no popup frames.
pub(crate) fn sync(
    _popups: &mut Vec<PopupWindow>,
    frames: Vec<PopupFrame>,
    _owner: &Window,
    _scale: f64,
    _event_loop: &ActiveEventLoop,
    _display: &OwnedDisplayHandle,
) -> Result<(), PlatformError> {
    if frames.is_empty() {
        Ok(())
    } else {
        Err(PlatformError::Window(
            "a popup cannot have a window of its own on macOS".into(),
        ))
    }
}
