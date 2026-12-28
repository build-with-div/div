//! Pointer Events types (RFC 0007 section 4): the web's `PointerEvent` and
//! `MouseEvent` data, read through [`crate::Event::pointer_info`] and
//! [`crate::Event::mouse_info`].

use crate::events::{Modifiers, MouseButton};

/// The device behind a pointer, as the web's `PointerEvent.pointerType`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum PointerType {
    /// A mouse or other mouse-like pointing device.
    Mouse,
    /// A pen or stylus.
    Pen,
    /// A touch contact.
    Touch,
}

impl PointerType {
    /// The web's name: `"mouse"`, `"pen"` or `"touch"`.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Mouse => "mouse",
            Self::Pen => "pen",
            Self::Touch => "touch",
        }
    }
}

/// A pointer's id, as the web's `PointerEvent.pointerId`. The mouse is 1,
/// as in Chromium; each touch or pen contact gets an id above 1 that no
/// active pointer uses.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct PointerId(pub i32);

impl PointerId {
    /// Identifier assigned to mouse input.
    pub const MOUSE: Self = Self(div_engine::MOUSE_POINTER_ID as i32);

    pub(crate) fn engine(self) -> u64 {
        self.0 as u64
    }
}

/// The pressed buttons, as the web's `MouseEvent.buttons` bits.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub struct Buttons(pub u16);

impl Buttons {
    /// No pointer buttons are held.
    pub const NONE: Self = Self(0);
    /// The main button, or the tip contact of a pen or touch pointer.
    pub const PRIMARY: Self = Self(1);
    /// The secondary mouse button or pen barrel button.
    pub const SECONDARY: Self = Self(2);
    /// The auxiliary mouse button.
    pub const AUXILIARY: Self = Self(4);
    /// The back mouse button.
    pub const BACK: Self = Self(8);
    /// The forward mouse button.
    pub const FORWARD: Self = Self(16);
    /// The pen eraser button.
    pub const ERASER: Self = Self(32);

    /// Return the raw bit mask, corresponding to DOM `buttons`.
    pub fn bits(self) -> u16 {
        self.0
    }

    /// Return whether no button bits are set.
    pub fn is_empty(self) -> bool {
        self.0 == 0
    }

    /// Return whether all bits in `other` are set.
    pub fn contains(self, other: Self) -> bool {
        self.0 & other.0 == other.0
    }

    /// The bit of `button`: the web numbers `button` and `buttons`
    /// differently for the auxiliary and secondary buttons.
    pub fn of(button: MouseButton) -> Self {
        match button {
            MouseButton::Main => Self::PRIMARY,
            MouseButton::Auxiliary => Self::AUXILIARY,
            MouseButton::Secondary => Self::SECONDARY,
            MouseButton::Back => Self::BACK,
            MouseButton::Forward => Self::FORWARD,
            MouseButton::Eraser => Self::ERASER,
        }
    }

    pub(crate) fn with(self, other: Self) -> Self {
        Self(self.0 | other.0)
    }

    pub(crate) fn without(self, other: Self) -> Self {
        Self(self.0 & !other.0)
    }
}

impl std::ops::BitOr for Buttons {
    type Output = Self;

    fn bitor(self, other: Self) -> Self {
        self.with(other)
    }
}

/// A point in CSS pixels.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Point {
    /// Horizontal coordinate in CSS pixels.
    pub x: f64,
    /// Vertical coordinate in CSS pixels.
    pub y: f64,
}

impl Point {
    /// Construct a point from its x and y coordinates in CSS pixels.
    pub fn new(x: f64, y: f64) -> Self {
        Self { x, y }
    }
}

/// The web's `MouseEvent` data.
#[derive(Debug, Clone, PartialEq)]
pub struct MouseInfo {
    /// The button that changed, or `None` for the web's -1, which pointer
    /// moves and pointer boundary events report.
    pub button: Option<MouseButton>,
    /// Button-state bit mask at the time of the event.
    pub buttons: Buttons,
    /// The viewport point.
    pub client: Point,
    /// The point in the target's padding box, through its transforms.
    pub offset: Point,
    /// The point on the screen: the client point plus the window's
    /// position, which is zero headless.
    pub screen: Point,
    /// The web's `movementX` and `movementY`: how far the pointer went since
    /// its last input, on `mousemove` and `pointermove`, and 0 on every other
    /// event.
    pub movement: Point,
    /// Keyboard modifiers held at the time of the event.
    pub modifiers: Modifiers,
    /// The web's `UIEvent.detail`: the click count on `mousedown`,
    /// `mouseup`, `click`, `auxclick` and `dblclick`, and 0 on every other
    /// mouse and pointer event, as Chromium sets it.
    pub detail: u32,
}

/// The web's `PointerEvent` data.
#[derive(Debug, Clone, PartialEq)]
pub struct PointerInfo {
    /// Positional and button data shared with mouse events.
    pub mouse: MouseInfo,
    /// Identifier of the pointer that produced the event.
    pub pointer_id: PointerId,
    /// Device kind that produced the event.
    pub pointer_type: PointerType,
    /// Whether this pointer is the primary pointer of its device kind.
    pub is_primary: bool,
    /// Width of the contact area in CSS pixels.
    pub width: f64,
    /// Height of the contact area in CSS pixels.
    pub height: f64,
    /// Normalized pressure in the range 0 to 1.
    pub pressure: f32,
    /// Normalized tangential pressure in the range -1 to 1.
    pub tangential_pressure: f32,
    /// Tilt along the x axis in degrees, like DOM `tiltX`.
    pub tilt_x: i32,
    /// Tilt along the y axis in degrees, like DOM `tiltY`.
    pub tilt_y: i32,
    /// Clockwise pen rotation about its axis in degrees.
    pub twist: i32,
    /// Angle above the input surface in radians.
    pub altitude_angle: f64,
    /// Angle around the surface normal in radians.
    pub azimuth_angle: f64,
}

impl PointerInfo {
    /// The web's defaults for a device that reports only position and
    /// buttons: pressure 0.5 while a button is pressed and 0 otherwise, a
    /// 1x1 contact, no tilt or twist, and the angles of a pen held upright.
    pub(crate) fn new(
        mouse: MouseInfo,
        pointer_id: PointerId,
        pointer_type: PointerType,
        is_primary: bool,
        pressure: Option<f32>,
    ) -> Self {
        let pressed = !mouse.buttons.is_empty();
        Self {
            mouse,
            pointer_id,
            pointer_type,
            is_primary,
            width: 1.0,
            height: 1.0,
            pressure: if pressed {
                pressure.unwrap_or(0.5)
            } else {
                0.0
            },
            tangential_pressure: 0.0,
            tilt_x: 0,
            tilt_y: 0,
            twist: 0,
            altitude_angle: std::f64::consts::FRAC_PI_2,
            azimuth_angle: 0.0,
        }
    }
}

/// One input from a pointing device, for [`crate::Document::dispatch_pointer_input`].
#[derive(Debug, Clone, PartialEq)]
pub struct PointerInput {
    /// Identifier of the pointer producing this input.
    pub pointer_id: PointerId,
    /// Device kind of the pointer producing this input.
    pub pointer_type: PointerType,
    /// The change to dispatch, such as movement or a press.
    pub kind: PointerInputKind,
    /// The viewport point.
    pub x: f32,
    /// Vertical position relative to the viewport in logical pixels.
    pub y: f32,
    /// The button pressed or released by a `Down` or `Up`. Ignored for other
    /// kinds.
    pub button: MouseButton,
    /// Keyboard modifiers held for this input.
    pub modifiers: Modifiers,
    /// The device's pressure, from 0 to 1, when it reports one.
    pub pressure: Option<f32>,
    /// The click count of a `Down` or `Up`, as the platform counted it
    /// ([`crate::click_count`]). `None` lets the document count it with
    /// the host platform's rule and default limits, at the time of the
    /// call. For a touch `Up` it is the tap count.
    pub click_count: Option<u32>,
    /// When it happened, in milliseconds on any clock that all inputs of a
    /// touch share. A fling's speed comes from it. `None` is the time of the
    /// call.
    pub time_ms: Option<f64>,
}

impl PointerInput {
    /// A mouse input with the primary button and no modifiers.
    pub fn mouse(kind: PointerInputKind, x: f32, y: f32) -> Self {
        Self {
            pointer_id: PointerId::MOUSE,
            pointer_type: PointerType::Mouse,
            kind,
            x,
            y,
            button: MouseButton::Main,
            modifiers: Modifiers::NONE,
            pressure: None,
            click_count: None,
            time_ms: None,
        }
    }

    /// A touch contact's input.
    pub fn touch(pointer_id: PointerId, kind: PointerInputKind, x: f32, y: f32) -> Self {
        Self {
            pointer_id,
            pointer_type: PointerType::Touch,
            ..Self::mouse(kind, x, y)
        }
    }

    /// Set the mouse button that changed for this input.
    pub fn with_button(mut self, button: MouseButton) -> Self {
        self.button = button;
        self
    }

    /// Set the modifier keys held for this input.
    pub fn with_modifiers(mut self, modifiers: Modifiers) -> Self {
        self.modifiers = modifiers;
        self
    }

    /// Set when the input happened, in milliseconds.
    pub fn at_time(mut self, time_ms: f64) -> Self {
        self.time_ms = Some(time_ms);
        self
    }

    /// Supply the click count instead of using the document's click counter.
    pub fn with_click_count(mut self, count: u32) -> Self {
        self.click_count = Some(count);
        self
    }
}

/// What a [`PointerInput`] does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PointerInputKind {
    /// The pointer moved without a button change.
    Move,
    /// A button is pressed, or a touch or pen contact starts.
    Down,
    /// A button is released, or a touch or pen contact ends.
    Up,
    /// The platform cancelled the pointer.
    Cancel,
    /// The pointer left the window. A pointer with a pressed button or a
    /// capture stays with the page: its leave does nothing, so report it
    /// again when the button came up outside.
    Leave,
    /// The pressed buttons came up where the platform could not see it, as
    /// over another program that took the mouse. The press and its capture
    /// end without a release or a click.
    ReleaseMissed,
}
