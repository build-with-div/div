//! Which mouse buttons were pressed in a window, and whether their release
//! can still reach it.
//!
//! A window system sends a drag to the window it began in, also outside that
//! window. winit reports that the pointer left all the same (Windows does so
//! at the first move outside), and nothing reports it after the release. A
//! release can also go elsewhere: another program or the compositor can take
//! the mouse during the drag.

use crate::PointerButton;

/// What the system knows about the mouse at an event.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct SystemMouse {
    /// Whether any button is down, where the system can be asked for its
    /// state at this event.
    pub down: Option<bool>,
    /// Whether a drag that leaves the window still reaches it.
    pub keeps_drags: bool,
}

/// The mouse buttons held since a press in the window or one of its popups.
#[derive(Debug, Default)]
pub(crate) struct MouseButtons {
    held: Vec<PointerButton>,
    /// The system showed a button down at the press. It doesn't for a press
    /// that another program posted, whose release will be posted as well.
    seen_down: bool,
}

impl MouseButtons {
    pub fn press(&mut self, button: PointerButton, system: SystemMouse) {
        if !self.held.contains(&button) {
            self.held.push(button);
        }
        self.seen_down = system.down == Some(true);
    }

    /// Whether this was the last button held.
    pub fn release(&mut self, button: PointerButton) -> bool {
        let before = self.held.len();
        self.held.retain(|held| *held != button);
        before > 0 && self.held.is_empty()
    }

    /// Whether the release of the held buttons went elsewhere, asked before a
    /// move or a leave (`leaving`) is reported. Nothing is held afterwards.
    pub fn release_missed(&mut self, system: SystemMouse, leaving: bool) -> bool {
        let missed = !self.held.is_empty()
            && match system.down {
                Some(down) => self.seen_down && (!down || (leaving && !system.keeps_drags)),
                None => leaving && !system.keeps_drags,
            };
        if missed {
            self.held.clear();
        }
        missed
    }
}

/// Whether `point` is in the client area, `size` wide and high, or in one of
/// the `popups`: left, top, width and height from the client area.
pub(crate) fn over_window(
    point: (f64, f64),
    size: (f64, f64),
    popups: impl IntoIterator<Item = (f64, f64, f64, f64)>,
) -> bool {
    std::iter::once((0.0, 0.0, size.0, size.1))
        .chain(popups)
        .any(|(left, top, width, height)| {
            (left..left + width).contains(&point.0) && (top..top + height).contains(&point.1)
        })
}

#[cfg(test)]
mod tests {
    use super::*;
    use PointerButton::{Left, Right};

    const WINDOWS_DOWN: SystemMouse = SystemMouse {
        down: Some(true),
        keeps_drags: true,
    };
    const WINDOWS_UP: SystemMouse = SystemMouse {
        down: Some(false),
        keeps_drags: false,
    };
    const X11: SystemMouse = SystemMouse {
        down: None,
        keeps_drags: true,
    };
    const WAYLAND: SystemMouse = SystemMouse {
        down: None,
        keeps_drags: false,
    };

    #[test]
    fn a_drag_out_of_the_window_keeps_its_press_until_the_last_release() {
        for system in [WINDOWS_DOWN, X11] {
            let mut mouse = MouseButtons::default();
            mouse.press(Left, system);
            mouse.press(Right, system);
            assert!(!mouse.release_missed(system, true));
            assert!(!mouse.release_missed(system, false));
            assert!(!mouse.release(Left));
            assert!(!mouse.release_missed(system, true));
            assert!(mouse.release(Right));
        }
    }

    #[test]
    fn a_release_without_a_press_ends_nothing() {
        let mut mouse = MouseButtons::default();
        assert!(!mouse.release(Left));
        assert!(!mouse.release_missed(WINDOWS_UP, true));
        assert!(!mouse.release_missed(WAYLAND, true));
    }

    #[test]
    fn a_release_that_went_elsewhere_is_noticed_once() {
        // The pointer is back with no button down.
        let mut mouse = MouseButtons::default();
        mouse.press(Left, WINDOWS_DOWN);
        assert!(mouse.release_missed(WINDOWS_UP, false));
        assert!(!mouse.release_missed(WINDOWS_UP, true));
        assert!(!mouse.release(Left));

        // Another window has the mouse, and the button is still down.
        let taken = SystemMouse {
            keeps_drags: false,
            ..WINDOWS_DOWN
        };
        mouse.press(Left, WINDOWS_DOWN);
        assert!(!mouse.release_missed(taken, false));
        assert!(mouse.release_missed(taken, true));

        // Wayland keeps the pointer on the surface while a button is held.
        mouse.press(Left, WAYLAND);
        assert!(!mouse.release_missed(WAYLAND, false));
        assert!(mouse.release_missed(WAYLAND, true));
    }

    #[test]
    fn a_posted_press_waits_for_its_posted_release() {
        let mut mouse = MouseButtons::default();
        mouse.press(Left, WINDOWS_UP);
        assert!(!mouse.release_missed(WINDOWS_UP, false));
        assert!(!mouse.release_missed(WINDOWS_UP, true));
        assert!(mouse.release(Left));
    }

    #[test]
    fn a_popup_counts_as_the_window() {
        let popup = [(150.0, 80.0, 100.0, 50.0)];
        assert!(over_window((0.0, 0.0), (200.0, 100.0), popup));
        assert!(!over_window((200.0, 50.0), (200.0, 100.0), popup));
        assert!(!over_window((-1.0, 50.0), (200.0, 100.0), popup));
        assert!(over_window((210.0, 120.0), (200.0, 100.0), popup));
        assert!(!over_window((210.0, 130.0), (200.0, 100.0), popup));
    }
}
