//! Normalized framework input events.

use crate::element::{Element, WeakElement};
use std::cell::{Cell, RefCell};
use std::rc::Rc;

/// The native editing operation reported by beforeinput and input callbacks.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum InputType {
    /// Insert text, as DOM `insertText`.
    InsertText,
    /// Insert a line break, as DOM `insertLineBreak`.
    InsertLineBreak,
    /// Split a paragraph, as DOM `insertParagraph`.
    InsertParagraph,
    /// Delete backward, as DOM `deleteContentBackward`.
    DeleteContentBackward,
    /// Delete forward, as DOM `deleteContentForward`.
    DeleteContentForward,
    /// Undo an edit, as DOM `historyUndo`.
    HistoryUndo,
    /// Redo an edit, as DOM `historyRedo`.
    HistoryRedo,
    /// Delete the preceding word, as DOM `deleteWordBackward`.
    DeleteWordBackward,
    /// Delete the following word, as DOM `deleteWordForward`.
    DeleteWordForward,
    /// Delete to the start of the visual line, as DOM
    /// `deleteSoftLineBackward`.
    DeleteSoftLineBackward,
    /// Delete to the end of the visual line, as DOM `deleteSoftLineForward`.
    DeleteSoftLineForward,
    /// Delete to the end of the paragraph, as DOM `deleteHardLineForward`.
    DeleteHardLineForward,
    /// Remove the cut selection, as DOM `deleteByCut`.
    DeleteByCut,
    /// Insert clipboard text, as DOM `insertFromPaste`.
    InsertFromPaste,
    /// An input method's preview or its final text.
    InsertCompositionText,
    /// Selected text that the mouse drags away.
    DeleteByDrag,
    /// Dragged text where the mouse drops it.
    InsertFromDrop,
    /// A suggestion that replaced the text, as DOM `insertReplacementText`.
    InsertReplacementText,
    /// The characters around the caret changed places, as DOM
    /// `insertTranspose`.
    InsertTranspose,
    /// Text that a key deleted comes back at the caret, as DOM
    /// `insertFromYank`.
    InsertFromYank,
}

impl InputType {
    /// Name used by the pinned Chromium reference for the equivalent operation.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::InsertText => "insertText",
            Self::InsertLineBreak => "insertLineBreak",
            Self::InsertParagraph => "insertParagraph",
            Self::DeleteContentBackward => "deleteContentBackward",
            Self::DeleteContentForward => "deleteContentForward",
            Self::HistoryUndo => "historyUndo",
            Self::HistoryRedo => "historyRedo",
            Self::DeleteWordBackward => "deleteWordBackward",
            Self::DeleteWordForward => "deleteWordForward",
            Self::DeleteSoftLineBackward => "deleteSoftLineBackward",
            Self::DeleteSoftLineForward => "deleteSoftLineForward",
            Self::DeleteHardLineForward => "deleteHardLineForward",
            Self::DeleteByCut => "deleteByCut",
            Self::InsertFromPaste => "insertFromPaste",
            Self::InsertCompositionText => "insertCompositionText",
            Self::DeleteByDrag => "deleteByDrag",
            Self::InsertFromDrop => "insertFromDrop",
            Self::InsertReplacementText => "insertReplacementText",
            Self::InsertTranspose => "insertTranspose",
            Self::InsertFromYank => "insertFromYank",
        }
    }
}

/// Immutable, owned metadata for a native editing callback.
/// Clones retain the original intent and nullable data after dispatch returns.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InputEventInfo {
    input_type: InputType,
    data: Option<String>,
    is_composing: bool,
}

impl InputEventInfo {
    /// Read the editing operation that produced this input event.
    pub fn input_type(&self) -> InputType {
        self.input_type
    }

    /// Inserted text, or None for deletion, history and line-break operations.
    pub fn data(&self) -> Option<&str> {
        self.data.as_deref()
    }

    /// Return whether the edit is part of an active input-method composition.
    pub fn is_composing(&self) -> bool {
        self.is_composing
    }
}

/// What a CSS transition or animation event is about, as the DOM's
/// `TransitionEvent` and `AnimationEvent` report it.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct AnimationEventInfo {
    /// The `@keyframes` name; empty for a transition.
    pub animation_name: String,
    /// The transition's CSS property; empty for an animation.
    pub property_name: String,
    /// The time the effect has run, in seconds, without its delay.
    pub elapsed_time: f64,
    /// The pseudo-element selector, or empty for the element itself.
    pub pseudo_element: &'static str,
}

/// A listener's position in the event dispatch path.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EventPhase {
    /// The event travels through ancestors toward the target.
    Capture,
    /// The event is at its target.
    Target,
    /// The event travels from the target through its ancestors.
    Bubble,
}

#[derive(Debug, Default)]
struct EventState {
    bubbles: bool,
    cancelable: bool,
    input_info: Option<InputEventInfo>,
    animation_info: Option<AnimationEventInfo>,
    mouse_info: Option<crate::pointer::MouseInfo>,
    pointer_info: Option<crate::pointer::PointerInfo>,
    timestamp_ns: u64,
    default_prevented: Cell<bool>,
    propagation_stopped: Cell<bool>,
    immediate_propagation_stopped: Cell<bool>,
    /// Set while a passive listener runs, as the DOM's "in passive listener
    /// flag": `prevent_default` does nothing then.
    in_passive_listener: Cell<bool>,
    dispatching: Cell<bool>,
    completed_propagation_stopped: Cell<bool>,
    completed_immediate_propagation_stopped: Cell<bool>,
    phase: Cell<Option<EventPhase>>,
    last_dispatch_phase: Cell<Option<EventPhase>>,
    target: RefCell<Option<WeakElement>>,
    current_target: RefCell<Option<WeakElement>>,
    related_target: RefCell<Option<WeakElement>>,
    submitter: Option<WeakElement>,
    toggle_source: Option<WeakElement>,
    data_transfer: Option<crate::drag_drop::DataTransfer>,
    detail: Option<Rc<dyn std::any::Any>>,
    physical_key: crate::keyboard::PhysicalKey,
}

impl EventState {
    fn for_type(event_type: &str) -> Rc<Self> {
        Rc::new(Self {
            bubbles: !matches!(
                event_type,
                "focus"
                    | "blur"
                    | "mouseenter"
                    | "mouseleave"
                    | "pointerenter"
                    | "pointerleave"
                    | "scroll"
                    | "scrollend"
                    | "resize"
            ),
            // Native input/change notifications report a completed mutation.
            // Chromium creates them as noncancelable; beforeinput remains
            // the application callback that may reject the pending edit.
            cancelable: !matches!(
                event_type,
                "focus"
                    | "blur"
                    | "focusin"
                    | "focusout"
                    | "input"
                    | "change"
                    | "search"
                    | "select"
                    | "selectionchange"
                    | "scroll"
                    | "scrollend"
                    | "resize"
                    | "visibilitychange"
                    // Chromium 147.0.7727.50 PointerEventFactory::
                    // SetEventSpecificFields and SetMouseEventAttributes in
                    // mouse_event_manager.cc. Explicit Event::new options
                    // are independent of these native source defaults.
                    | "pointerenter"
                    | "pointerleave"
                    | "pointercancel"
                    | "mouseenter"
                    | "mouseleave"
                    | "mousecancel"
                    | "gotpointercapture"
                    | "lostpointercapture"
                    // HTML's drag-and-drop events table.
                    | "dragleave"
                    | "dragend"
            ),
            ..Self::default()
        })
    }
}

pub(crate) struct DispatchScope<'a> {
    event: &'a Event,
}

impl Drop for DispatchScope<'_> {
    fn drop(&mut self) {
        // Chromium's post-dispatch cleanup resets both stop flags so the same
        // owned event may be dispatched again. Cancellation remains set. The
        // C facade's existing result flags use completed-route snapshots.
        self.event
            .state
            .completed_propagation_stopped
            .set(self.event.state.propagation_stopped.replace(false));
        self.event
            .state
            .completed_immediate_propagation_stopped
            .set(
                self.event
                    .state
                    .immediate_propagation_stopped
                    .replace(false),
            );
        self.event.state.dispatching.set(false);
        *self.event.state.current_target.borrow_mut() = None;
        self.event.state.phase.set(None);
    }
}

/// Holds the "in passive listener flag" while one listener runs.
pub(crate) struct PassiveListenerScope<'a> {
    event: &'a Event,
}

impl Drop for PassiveListenerScope<'_> {
    fn drop(&mut self) {
        self.event.state.in_passive_listener.set(false);
    }
}

pub(crate) struct ListenerScope<'a> {
    event: &'a Event,
}

impl Drop for ListenerScope<'_> {
    fn drop(&mut self) {
        *self.event.state.current_target.borrow_mut() = None;
        self.event.state.phase.set(None);
    }
}

/// Event value shared by capture, target, and bubble listeners.
#[derive(Debug, Clone)]
pub struct Event {
    /// Event name, such as `click` or `keydown`.
    pub event_type: String,
    /// Pointer x coordinate in viewport-relative CSS pixels.
    pub mouse_x: f32,
    /// Pointer y coordinate in viewport-relative CSS pixels.
    pub mouse_y: f32,
    /// A `wheel` event's deltas, as the DOM's `WheelEvent.deltaX` and
    /// `deltaY`: positive scrolls right or down, in [`Self::delta_mode`]'s
    /// unit. Zero for other events.
    pub delta_x: f32,
    /// Vertical wheel delta in the event's delta mode.
    pub delta_y: f32,
    /// The unit of [`Self::delta_x`] and [`Self::delta_y`], as the DOM's
    /// `WheelEvent.deltaMode`. Native wheels and touchpads report pixels.
    pub delta_mode: WheelDeltaMode,
    /// Numeric mouse button for compatibility with the native event interface.
    pub mouse_button: i32,
    /// Numeric key code for compatibility with the native event interface.
    pub key_code: i32,
    /// Text provided with the key event, or an empty string when there is none.
    pub key_text: String,
    /// True for a `keydown` the platform repeats while the key is held, as
    /// the DOM's `KeyboardEvent.repeat`. False for every other event.
    pub repeat: bool,
    /// Snapshot of the modifier keys as a native event bit mask.
    pub modifiers: i32,
    /// Identifier of the pointer involved in the event.
    pub pointer_id: u64,
    /// Whether an input-method composition is active for this event.
    pub is_composing: bool,
    /// A `beforetoggle` or `toggle` event's state before the change, as the
    /// DOM's `ToggleEvent.oldState`: `"open"` or `"closed"`. Empty for
    /// other events.
    pub old_state: String,
    /// A `beforetoggle` or `toggle` event's state after the change, as the
    /// DOM's `ToggleEvent.newState`: `"open"` or `"closed"`. Empty for
    /// other events.
    pub new_state: String,
    state: Rc<EventState>,
}

impl Event {
    /// Create an application event with explicit propagation and cancellation
    /// options. Payload fields may be filled before native dispatch. This does
    /// not perform an edit or synthesize platform input.
    ///
    /// Use [`Self::native`] for the framework's native source defaults, or the
    /// normalized Document input methods for editing and platform defaults.
    pub fn new(event_type: impl Into<String>, bubbles: bool, cancelable: bool) -> Self {
        let mut event = Self::keyboard(event_type, 0, None, Modifiers::NONE);
        let state = Rc::get_mut(&mut event.state).expect("new event state");
        state.bubbles = bubbles;
        state.cancelable = cancelable;
        event
    }

    /// The event with application data on it, as the DOM's
    /// `new CustomEvent(type, { detail })`. Listeners read it with
    /// [`Self::detail`].
    ///
    /// ```no_run
    /// # use div::prelude::*;
    /// struct Picked { color: u32 }
    ///
    /// # fn example(swatch: &Element) -> Result<(), Box<dyn std::error::Error>> {
    /// let event = Event::new("picked", true, false).with_detail(Picked { color: 0xff8800 });
    /// current_document().dispatch_event(swatch, &event)?;
    /// # Ok(())
    /// # }
    /// # fn listener(event: &Event) {
    /// if let Some(picked) = event.detail::<Picked>() {
    ///     println!("{:x}", picked.color);
    /// }
    /// # }
    /// ```
    pub fn with_detail(mut self, detail: impl std::any::Any) -> Self {
        // A clone of a dispatched event keeps its own data.
        match Rc::get_mut(&mut self.state) {
            Some(state) => state.detail = Some(Rc::new(detail)),
            None => {
                let mut event = Self::new(
                    self.event_type.clone(),
                    self.state.bubbles,
                    self.state.cancelable,
                );
                Rc::get_mut(&mut event.state)
                    .expect("new event state")
                    .detail = Some(Rc::new(detail));
                self.state = event.state;
            }
        }
        self
    }

    /// The data that [`Self::with_detail`] put on the event, or `None` when
    /// there is none or it has another type.
    pub fn detail<T: 'static>(&self) -> Option<&T> {
        self.state.detail.as_deref()?.downcast_ref()
    }

    /// Create a raw event using the framework's normalized native source
    /// policy and an optional source timestamp (zero means unavailable).
    /// Native pointer enter/leave/cancel events are noncancelable; enter and
    /// leave do not bubble. Explicit [`Self::new`] options remain independent.
    /// Raw input events carry no typed editing intent; use Document's input
    /// operations when an edit and owned input metadata are required.
    pub fn native(event_type: impl Into<String>, timestamp_ns: u64) -> Self {
        let mut event = Self::keyboard(event_type, 0, None, Modifiers::NONE);
        event.is_composing = matches!(
            event.event_type.as_str(),
            "compositionstart" | "compositionupdate"
        );
        Rc::get_mut(&mut event.state)
            .expect("new event state")
            .timestamp_ns = timestamp_ns;
        event
    }

    pub(crate) fn pointer(
        event_type: impl Into<String>,
        pointer_id: u64,
        x: f32,
        y: f32,
        button: MouseButton,
        modifiers: Modifiers,
    ) -> Self {
        let event_type = event_type.into();
        let state = EventState::for_type(&event_type);
        Self {
            event_type,
            mouse_x: x,
            mouse_y: y,
            delta_x: 0.0,
            delta_y: 0.0,
            delta_mode: WheelDeltaMode::Pixel,
            mouse_button: button as i32,
            key_code: 0,
            key_text: String::new(),
            repeat: false,
            modifiers: modifiers.bits() as i32,
            pointer_id,
            is_composing: false,
            old_state: String::new(),
            new_state: String::new(),
            state,
        }
    }

    pub(crate) fn keyboard(
        event_type: impl Into<String>,
        key_code: i32,
        key_text: Option<&str>,
        modifiers: Modifiers,
    ) -> Self {
        let event_type = event_type.into();
        let state = EventState::for_type(&event_type);
        Self {
            event_type,
            mouse_x: 0.0,
            mouse_y: 0.0,
            delta_x: 0.0,
            delta_y: 0.0,
            delta_mode: WheelDeltaMode::Pixel,
            mouse_button: -1,
            key_code,
            key_text: key_text.unwrap_or_default().to_owned(),
            repeat: false,
            modifiers: modifiers.bits() as i32,
            pointer_id: 0,
            is_composing: false,
            old_state: String::new(),
            new_state: String::new(),
            state,
        }
    }

    #[cfg(feature = "ffi-integration")]
    #[doc(hidden)]
    pub fn click_for_native_facade(timestamp_ns: u64) -> Self {
        let mut event = Self::pointer("click", 0, 0.0, 0.0, MouseButton::Main, Modifiers::NONE);
        Rc::get_mut(&mut event.state)
            .expect("new event state")
            .timestamp_ns = timestamp_ns;
        event
    }

    /// The key of a `keydown`, `keypress` or `keyup` event, as the DOM's
    /// `KeyboardEvent.key`: named keys from the key code, so native and
    /// headless input agree; `Space` for the space bar; `Char` for a key that
    /// produces one character, in the case it was typed. `None` for other
    /// event types and for keys Div does not name.
    ///
    /// A `keypress` carries the character's code in [`Self::key_code`], as
    /// the DOM's `charCode`, so its key comes from its text.
    pub fn key(&self) -> Option<crate::Key> {
        match self.event_type.as_str() {
            "keydown" | "keyup" => crate::Key::from_code_and_text(self.key_code, &self.key_text),
            "keypress" => match self.key_text.as_str() {
                "Enter" => Some(crate::Key::Enter),
                "Delete" => Some(crate::Key::Delete),
                text => crate::Key::from_code_and_text(0, text),
            },
            _ => None,
        }
    }

    /// The key a `keydown`, `keypress` or `keyup` event is about by its
    /// place on the keyboard, as the DOM's `KeyboardEvent.code`: `"KeyW"` is
    /// the key above `S` on every layout, whatever it types. Use it for keys
    /// chosen by position, such as W, A, S and D in a game, and
    /// [`Self::key`] for everything else. Empty for other events and for keys
    /// the system does not identify.
    ///
    /// An event dispatched without a native key has the code of its key on a
    /// US keyboard.
    pub fn code(&self) -> &str {
        &self.state.physical_key.code
    }

    /// Which of the keys with the same meaning a key event is about, as the
    /// DOM's `KeyboardEvent.location`: the left or the right Shift, or the
    /// Enter of the keypad.
    pub fn location(&self) -> crate::KeyLocation {
        self.state.physical_key.location
    }

    pub(crate) fn with_physical_key(mut self, key: &crate::keyboard::PhysicalKey) -> Self {
        Rc::get_mut(&mut self.state)
            .expect("new event state")
            .physical_key = key.clone();
        self
    }

    /// Timestamp supplied by the native event source, or zero when unavailable.
    pub fn timestamp_ns(&self) -> u64 {
        self.state.timestamp_ns
    }

    /// A dialog's `beforetoggle` or `toggle` event, which does not bubble,
    /// with its old and new states.
    pub(crate) fn toggle(
        event_type: &str,
        cancelable: bool,
        old_state: &str,
        new_state: &str,
    ) -> Self {
        let mut event = Self::new(event_type, false, cancelable);
        event.old_state = old_state.to_owned();
        event.new_state = new_state.to_owned();
        event
    }

    pub(crate) fn input(
        event_type: &str,
        key_code: i32,
        key_text: Option<&str>,
        modifiers: Modifiers,
        input_type: InputType,
        data: Option<&str>,
        is_composing: bool,
    ) -> Self {
        let mut event = Self::keyboard(event_type, key_code, key_text, modifiers);
        event.is_composing = is_composing;
        let state = Rc::get_mut(&mut event.state).expect("new event state is uniquely owned");
        // Input Events Level 2, section 4.1.2: an app can't cancel the text of
        // a composition.
        state.cancelable &= input_type != InputType::InsertCompositionText;
        state.input_info = Some(InputEventInfo {
            input_type,
            data: data.map(str::to_owned),
            is_composing,
        });
        event
    }

    /// A drag event's data, as the web's `DragEvent.dataTransfer`.
    pub fn data_transfer(&self) -> Option<&crate::drag_drop::DataTransfer> {
        self.state.data_transfer.as_ref()
    }

    /// Clipboard data carried by a copy, cut or paste event.
    pub fn clipboard_data(&self) -> Option<&crate::drag_drop::DataTransfer> {
        if matches!(self.event_type.as_str(), "copy" | "cut" | "paste") {
            self.data_transfer()
        } else {
            None
        }
    }

    pub(crate) fn set_data_transfer(&mut self, data: crate::drag_drop::DataTransfer) {
        Rc::get_mut(&mut self.state)
            .expect("new event state")
            .data_transfer = Some(data);
    }

    /// The web's `MouseEvent` data of a mouse, pointer, `click`,
    /// `auxclick` or `contextmenu` event from a pointing device.
    pub fn mouse_info(&self) -> Option<&crate::pointer::MouseInfo> {
        self.state
            .pointer_info
            .as_ref()
            .map(|info| &info.mouse)
            .or(self.state.mouse_info.as_ref())
    }

    /// The web's `PointerEvent` data of a pointer, `click`, `auxclick` or
    /// `contextmenu` event from a pointing device.
    pub fn pointer_info(&self) -> Option<&crate::pointer::PointerInfo> {
        self.state.pointer_info.as_ref()
    }

    /// A native pointer event with its typed data. The flat fields repeat
    /// it: `mouse_button` is -1 for no button and `pointer_id` is the id.
    pub(crate) fn from_pointer_info(
        event_type: impl Into<String>,
        info: crate::pointer::PointerInfo,
    ) -> Self {
        let mouse = &info.mouse;
        let mut event = Self::pointer(
            event_type,
            info.pointer_id.0 as u64,
            mouse.client.x as f32,
            mouse.client.y as f32,
            MouseButton::Main,
            mouse.modifiers,
        );
        event.mouse_button = mouse.button.map_or(-1, |button| button as i32);
        Rc::get_mut(&mut event.state)
            .expect("new event state")
            .pointer_info = Some(info);
        event
    }

    /// A native compatibility mouse event with its typed data. Its flat
    /// `pointer_id` names the pointer that caused it.
    pub(crate) fn from_mouse_info(
        event_type: impl Into<String>,
        pointer_id: u64,
        info: crate::pointer::MouseInfo,
    ) -> Self {
        let mut event = Self::pointer(
            event_type,
            pointer_id,
            info.client.x as f32,
            info.client.y as f32,
            MouseButton::Main,
            info.modifiers,
        );
        event.mouse_button = info.button.map_or(0, |button| button as i32);
        Rc::get_mut(&mut event.state)
            .expect("new event state")
            .mouse_info = Some(info);
        event
    }

    /// A CSS transition's or animation's data, for its events only.
    pub fn animation_info(&self) -> Option<&AnimationEventInfo> {
        self.state.animation_info.as_ref()
    }

    /// A CSS transition or animation event. Chromium 147 lets every one
    /// bubble and be canceled (`css-animations-v1`).
    pub(crate) fn css_animation(event: &div_engine::CssAnimationEvent) -> Self {
        let event_type = event.kind.event_type();
        let mut out = Self::new(event_type, true, true);
        let (animation_name, property_name) = if event.kind.is_transition() {
            (String::new(), event.name.clone())
        } else {
            (event.name.clone(), String::new())
        };
        Rc::get_mut(&mut out.state)
            .expect("a new event has one owner")
            .animation_info = Some(AnimationEventInfo {
            animation_name,
            property_name,
            elapsed_time: event.elapsed_time,
            pseudo_element: event.pseudo_element,
        });
        out
    }

    /// Immutable native editing intent and nullable data.
    /// Returns None for events without a typed editing operation. The owned
    /// metadata remains unchanged in saved clones after dispatch or teardown.
    pub fn input_info(&self) -> Option<&InputEventInfo> {
        self.state.input_info.as_ref()
    }

    pub(crate) fn wheel(
        x: f32,
        y: f32,
        dx: f32,
        dy: f32,
        mode: WheelDeltaMode,
        modifiers: Modifiers,
    ) -> Self {
        // Chromium 147 reports `button` 0 for a wheel event, as for every
        // mouse event without a changed button.
        let mut event = Self::pointer("wheel", 0, x, y, MouseButton::Main, modifiers);
        event.delta_x = dx;
        event.delta_y = dy;
        event.delta_mode = mode;
        event
    }

    pub(crate) fn focus(event_type: &str, related_target: Option<WeakElement>) -> Self {
        let event = Self::keyboard(event_type, 0, None, Modifiers::NONE);
        *event.state.related_target.borrow_mut() = related_target;
        event
    }

    /// A popover's `beforetoggle` or `toggle` event, with the element that
    /// showed or hid it.
    pub(crate) fn popover_toggle(
        event_type: &str,
        cancelable: bool,
        old_state: &str,
        new_state: &str,
        source: Option<WeakElement>,
    ) -> Self {
        let mut event = Self::toggle(event_type, cancelable, old_state, new_state);
        Rc::get_mut(&mut event.state)
            .expect("new event state")
            .toggle_source = source;
        event
    }

    pub(crate) fn submit(submitter: Option<WeakElement>) -> Self {
        let mut event = Self::new("submit", true, true);
        Rc::get_mut(&mut event.state)
            .expect("new event state")
            .submitter = submitter;
        event
    }

    pub(crate) fn set_phase(&self, phase: EventPhase) {
        self.state.phase.set(Some(phase));
        self.state.last_dispatch_phase.set(Some(phase));
    }

    pub(crate) fn is_dispatching(&self) -> bool {
        self.state.dispatching.get()
    }

    pub(crate) fn set_dispatch_target(&self, target: WeakElement) {
        *self.state.target.borrow_mut() = Some(target);
    }

    pub(crate) fn dispatch_scope(&self) -> Result<DispatchScope<'_>, crate::Error> {
        if self.state.dispatching.replace(true) {
            return Err(crate::Error::ReentrantMutation);
        }
        self.state.last_dispatch_phase.set(None);
        self.state.completed_propagation_stopped.set(false);
        self.state
            .completed_immediate_propagation_stopped
            .set(false);
        Ok(DispatchScope { event: self })
    }

    /// Preserve the legacy facade's completed-route phase without retaining an
    /// active listener or duplicating the native route. Rust phase() is None
    /// once callbacks return.
    #[cfg(feature = "ffi-integration")]
    #[doc(hidden)]
    pub fn last_dispatch_phase_for_native_facade(&self) -> Option<EventPhase> {
        self.state.last_dispatch_phase.get()
    }

    #[cfg(feature = "ffi-integration")]
    #[doc(hidden)]
    pub fn completed_propagation_stopped_for_native_facade(&self) -> bool {
        self.state.completed_propagation_stopped.get()
    }

    #[cfg(feature = "ffi-integration")]
    #[doc(hidden)]
    pub fn completed_immediate_propagation_stopped_for_native_facade(&self) -> bool {
        self.state.completed_immediate_propagation_stopped.get()
    }

    pub(crate) fn listener_scope(
        &self,
        target: WeakElement,
        current_target: WeakElement,
    ) -> ListenerScope<'_> {
        *self.state.target.borrow_mut() = Some(target);
        *self.state.current_target.borrow_mut() = Some(current_target);
        ListenerScope { event: self }
    }

    /// The current dispatch phase, or `None` after callbacks have returned.
    pub fn phase(&self) -> Option<EventPhase> {
        self.state.phase.get()
    }

    /// The element that received the event, including a pointer-capture target.
    ///
    /// The event retains a weak, generation-checked handle. A saved event can
    /// still resolve its target while that element and document are live, but
    /// does not keep either alive. Returns `None` after they are destroyed.
    pub fn target(&self) -> Option<Element> {
        self.state.target.borrow().as_ref()?.upgrade()
    }

    /// The element whose listener is currently running.
    ///
    /// This follows the shared capture/target/bubble route and is cleared
    /// when callbacks return, including early returns and panic unwinding.
    /// Saved clones observe the same current listener while dispatch runs.
    pub fn current_target(&self) -> Option<Element> {
        self.state.current_target.borrow().as_ref()?.upgrade()
    }

    /// The other element in a native focus transfer.
    ///
    /// For `blur` and `focusout`, this is the pending focus destination; for
    /// `focus` and `focusin`, it is the previous focused element. Initial
    /// focus, clearing focus, and a transfer redirected by a blur callback
    /// can have no related element. Other event types return `None`.
    ///
    /// Like [`Self::target`], this uses a weak, generation-checked handle.
    /// Saved events do not retain the element or document and return `None`
    /// after either is destroyed.
    pub fn related_target(&self) -> Option<Element> {
        self.state.related_target.borrow().as_ref()?.upgrade()
    }

    /// The submit button a `submit` event comes from, as the DOM's
    /// `SubmitEvent.submitter`. `None` when the form was submitted without
    /// one, by Enter in a form that has no submit button or by
    /// [`Element::request_submit`] without a submitter, and for other event
    /// types. Like [`Self::target`], it doesn't keep the element alive.
    pub fn submitter(&self) -> Option<Element> {
        self.state.submitter.as_ref()?.upgrade()
    }

    /// The element a popover's `beforetoggle` or `toggle` event comes
    /// from, as the DOM's `ToggleEvent.source`: the `popovertarget` button,
    /// or the source given to [`Element::show_popover`] or
    /// [`Element::toggle_popover`]. `None` otherwise. Like
    /// [`Self::target`], it doesn't keep the element alive.
    pub fn source(&self) -> Option<Element> {
        self.state.toggle_source.as_ref()?.upgrade()
    }

    #[cfg(feature = "ffi-integration")]
    #[doc(hidden)]
    pub fn related_node_for_native_facade(&self) -> Option<div_engine::NodeHandle> {
        self.related_target().map(|element| element.handle)
    }

    /// Whether this normalized event visits ancestor bubble listeners.
    pub fn bubbles(&self) -> bool {
        self.state.bubbles
    }

    /// Whether [`Self::prevent_default`] can cancel this event's default action.
    /// Native focus, blur, focusin and focusout notifications are noncancelable.
    pub fn cancelable(&self) -> bool {
        self.state.cancelable
    }

    /// Cancel the event's default action, if it is cancelable. Inside a
    /// passive listener this does nothing, as on the web.
    pub fn prevent_default(&self) {
        if self.cancelable() && !self.state.in_passive_listener.get() {
            self.state.default_prevented.set(true);
        }
    }

    /// Set the "in passive listener flag" for a listener. It is cleared when
    /// the scope drops, also when the listener fails or panics.
    pub(crate) fn passive_listener_scope(&self, passive: bool) -> PassiveListenerScope<'_> {
        self.state.in_passive_listener.set(passive);
        PassiveListenerScope { event: self }
    }

    /// Return whether a listener has prevented the default action.
    pub fn default_prevented(&self) -> bool {
        self.state.default_prevented.get()
    }

    /// Stop propagation beyond the current target without preventing other listeners on it.
    pub fn stop_propagation(&self) {
        self.state.propagation_stopped.set(true);
    }

    /// Stop subsequent listeners on the current target and stop further propagation.
    pub fn stop_immediate_propagation(&self) {
        self.state.propagation_stopped.set(true);
        self.state.immediate_propagation_stopped.set(true);
    }

    /// Read whether further propagation has been stopped.
    pub fn propagation_stopped(&self) -> bool {
        self.state.propagation_stopped.get()
    }

    /// Read whether subsequent listeners on the current target have been stopped.
    pub fn immediate_propagation_stopped(&self) -> bool {
        self.state.immediate_propagation_stopped.get()
    }

    pub(crate) fn editing_host_composition(event_type: &str, text: &str) -> Self {
        let mut event = Self::keyboard(event_type, 0, Some(text), Modifiers::NONE);
        event.is_composing = event_type != "compositionend";
        event
    }

    pub(crate) fn composition(event_type: &str, text: &str) -> Self {
        let mut event = Self::keyboard(event_type, 0, Some(text), Modifiers::NONE);
        event.is_composing = event_type != "compositionend";
        let state = Rc::get_mut(&mut event.state).expect("new event state");
        // UI Events 5.7.2: only the start can be cancelled.
        state.cancelable = event_type == "compositionstart";
        event
    }
}

/// Mouse input dispatched by the legacy mouse-only interface.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MouseEventType {
    /// A mouse button went down.
    Down,
    /// A mouse button went up.
    Up,
    /// The mouse moved.
    Move,
}

/// The unit of a wheel event's deltas, as the DOM's `WheelEvent.deltaMode`.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub enum WheelDeltaMode {
    /// `DOM_DELTA_PIXEL` (0): CSS pixels.
    #[default]
    Pixel = 0,
    /// `DOM_DELTA_LINE` (1): lines.
    Line = 1,
    /// `DOM_DELTA_PAGE` (2): pages.
    Page = 2,
}

/// A mouse or pen button, numbered as the web's `MouseEvent.button`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[repr(i32)]
pub enum MouseButton {
    /// Usually the left button.
    Main = 0,
    /// Usually the wheel or middle button.
    Auxiliary = 1,
    /// Usually the right button.
    Secondary = 2,
    /// The back button, usually the fourth mouse button.
    Back = 3,
    /// The forward button, usually the fifth mouse button.
    Forward = 4,
    /// A pen's eraser.
    Eraser = 5,
}

#[allow(non_upper_case_globals)]
impl MouseButton {
    /// Alias for the main button.
    #[deprecated(note = "use `MouseButton::Main`, the web's name")]
    pub const Left: Self = Self::Main;
    /// Alias for the auxiliary button.
    #[deprecated(note = "use `MouseButton::Auxiliary`, the web's name")]
    pub const Middle: Self = Self::Auxiliary;
    /// Alias for the secondary button.
    #[deprecated(note = "use `MouseButton::Secondary`, the web's name")]
    pub const Right: Self = Self::Secondary;
}

/// The kind of keyboard input dispatched by a platform adapter.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KeyEventType {
    /// A key went down.
    Down,
    /// A key went up.
    Up,
    /// A text-producing keyboard input.
    Char,
}

impl KeyEventType {
    pub(crate) fn name(self) -> &'static str {
        match self {
            Self::Down => "keydown",
            Self::Up => "keyup",
            Self::Char => "input",
        }
    }
}

/// Bit mask of keyboard modifiers active for an input event.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Modifiers(pub u32);

impl Modifiers {
    /// No modifiers are held.
    pub const NONE: Self = Self(0);
    /// The Shift modifier.
    pub const SHIFT: Self = Self(1);
    /// The Control modifier.
    pub const CTRL: Self = Self(2);
    /// The Alt modifier.
    pub const ALT: Self = Self(4);
    /// The Meta modifier.
    pub const META: Self = Self(8);

    /// Return the raw modifier bit mask.
    pub fn bits(self) -> u32 {
        self.0
    }

    /// These flags with those of `other` cleared.
    pub(crate) fn without(self, other: Self) -> Self {
        Self(self.0 & !other.0)
    }

    /// Return whether all bits in `other` are set.
    pub fn contains(self, other: Self) -> bool {
        self.0 & other.0 == other.0
    }
}

impl std::ops::BitOr for Modifiers {
    type Output = Self;

    fn bitor(self, rhs: Self) -> Self {
        Self(self.0 | rhs.0)
    }
}

impl std::ops::BitOrAssign for Modifiers {
    fn bitor_assign(&mut self, rhs: Self) {
        self.0 |= rhs.0;
    }
}

pub(crate) type EventCallback = Rc<dyn Fn(&Event)>;

#[derive(Clone)]
pub(crate) struct Listener {
    pub options: ListenerOptions,
    pub callback: EventCallback,
}

/// How [`Element::on_with`] adds a listener, as the DOM's
/// `AddEventListenerOptions`.
///
/// [`Element::on_with`]: crate::Element::on_with
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct ListenerOptions {
    /// Listen in the capture phase, as [`Element::on_capture`] does.
    ///
    /// [`Element::on_capture`]: crate::Element::on_capture
    pub capture: bool,
    /// Remove the listener before it is first called.
    pub once: bool,
    /// Make [`Event::prevent_default`] do nothing inside the listener.
    ///
    /// `None` is the web's default, which Chromium 147 resolves in
    /// `EventTarget::SetDefaultAddEventListenerOptions`: passive for
    /// `touchstart`, `touchmove`, `wheel` and `mousewheel` on a top-level
    /// node (the window, the document, its element or its body, which a
    /// native document's root stands for), and not passive otherwise.
    pub passive: Option<bool>,
}

impl ListenerOptions {
    /// The passive flag the listener gets on `top_level` or another node.
    pub(crate) fn resolved_passive(self, event_type: &str, top_level: bool) -> bool {
        self.passive.unwrap_or(
            top_level
                && matches!(
                    event_type,
                    "touchstart" | "touchmove" | "wheel" | "mousewheel"
                ),
        )
    }
}

/// One listener added by [`Element::on`], [`Element::on_capture`],
/// [`Element::on_with`] or [`MediaQueryList::on_change`], as the callback
/// and capture flag identify a listener for the DOM's `removeEventListener`.
///
/// It is a handle: dropping it leaves the listener in place, as forgetting a
/// callback does on the web. [`Self::remove`] removes exactly this listener.
///
/// [`Element::on`]: crate::Element::on
/// [`Element::on_capture`]: crate::Element::on_capture
/// [`Element::on_with`]: crate::Element::on_with
/// [`MediaQueryList::on_change`]: crate::MediaQueryList::on_change
#[derive(Debug, Clone)]
pub struct ListenerHandle {
    pub(crate) document: std::rc::Weak<crate::document::DocumentInner>,
    pub(crate) id: u64,
}

impl ListenerHandle {
    /// Remove this listener. If it is removed during a dispatch, it is not
    /// called for the rest of it. Removing it again, after its element was
    /// removed, or after the document is gone does nothing.
    pub fn remove(&self) -> Result<(), crate::Error> {
        let Some(inner) = self.document.upgrade() else {
            return Ok(());
        };
        crate::Document { inner }.remove_listener(self.id)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn event_control_state_is_shared_by_clones() {
        let event = Event::pointer("click", 0, 1.0, 2.0, MouseButton::Main, Modifiers::CTRL);
        let clone = event.clone();
        clone.prevent_default();
        assert!(event.default_prevented());
        assert_eq!(event.modifiers, Modifiers::CTRL.bits() as i32);
    }
}
