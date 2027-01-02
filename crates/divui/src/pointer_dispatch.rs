//! Pointer Events dispatch (RFC 0007 section 4), in Chromium 147's order.
//!
//! The order and suppression rules are pinned by the oracle
//! `tests/fidelity/fixtures/pointer-events-v1` (a Windows and a Linux X11
//! capture; `crates/divui/tests/pointer_events_oracle.rs`):
//!
//! - Pending capture is processed first: `lostpointercapture`, then
//!   `gotpointercapture`.
//! - Boundary events follow: `pointerout`, `pointerleave` (innermost
//!   first), `pointerover`, `pointerenter` (outermost first), then the same
//!   four as mouse events for a mouse or pen.
//! - The pointer event goes to the target, then the compatibility mouse
//!   event. A second button pressed or a button released while another is
//!   held is a `pointermove`. A cancelled `pointerdown` suppresses
//!   `mousedown`, `mousemove` and `mouseup` until every button is released;
//!   focus is `mousedown`'s default, so it does not move either.
//! - After the last button is released, capture ends with
//!   `lostpointercapture`, then the release clicks: `click` for the main
//!   button, `auxclick` for another, and `contextmenu` after the secondary
//!   button's `auxclick`. A pointer whose capture ended is hit-tested again.
//! - A touch is captured by its `pointerdown` target before that event, and
//!   leaves its whole hover path when lifted. A tap (a touch that never moved
//!   more than 15px, `max_touch_move_in_pixels_for_click_` in
//!   `ui/events/gesture_detection/gesture_configuration.h`) then fires the
//!   compatibility mouse events through the mouse and a `click`.
//! - Click counts (`detail`) come from [`crate::click_count`]: the input's
//!   own count, or the document's counter. `detail` is the count on
//!   `mousedown`, `mouseup`, `click`, `auxclick` and `dblclick`, and 0
//!   elsewhere. A main-button `click` (or a tap's) whose count is 2 is
//!   followed by `dblclick` at the same target. On Linux `contextmenu`
//!   follows the secondary button's `mousedown`; on Windows it follows its
//!   `auxclick`. The oracle is `tests/fidelity/fixtures/click-count-v1`.
//!   Inputs are timed when the document receives them, since platform
//!   input carries no time of its own here; Chromium uses the message's
//!   time.

use super::*;
use crate::click_count::{
    ClickCountRule, ClickCounter, ClickInput, DoubleClickSettings, TapCounter,
};
use crate::pointer::{
    Buttons, MouseInfo, Point, PointerId, PointerInfo, PointerInput, PointerInputKind, PointerType,
};
use div_engine::{CaptureChange, PointerUpdate, ScrollBarInput};

/// The distance a touch may move and still tap, in CSS pixels.
const TAP_SLOP: f32 = super::touch_pan::TAP_SLOP as f32;

/// Whether `contextmenu` follows the secondary button's press, as on Linux,
/// rather than its release, as on Windows.
const CONTEXTMENU_ON_PRESS: bool = !cfg!(target_os = "windows");

#[derive(Debug)]
pub(crate) struct PointerDispatchState {
    pointers: HashMap<PointerId, ActivePointer>,
    clicks: ClickCounter,
    taps: TapCounter,
    /// The clock of the click and tap counters.
    pub(super) epoch: std::time::Instant,
    /// The fingers on the page and the pan they make.
    pub(super) pan: Option<super::touch_pan::Pan>,
}

impl Default for PointerDispatchState {
    fn default() -> Self {
        Self {
            pointers: HashMap::new(),
            clicks: ClickCounter::new(ClickCountRule::host(), DoubleClickSettings::DEFAULT),
            taps: TapCounter::new(),
            epoch: std::time::Instant::now(),
            pan: None,
        }
    }
}

#[derive(Debug, Clone, Copy)]
struct ActivePointer {
    pointer_type: PointerType,
    buttons: Buttons,
    is_primary: bool,
    /// The `pointerdown` was cancelled: compatibility mouse events are
    /// suppressed until every button is released.
    suppress_mouse: bool,
    down_at: (f32, f32),
    /// When the first button was pressed or the touch started, on the
    /// counters' clock.
    down_time: std::time::Duration,
    /// The point of its last input, for `movementX` and `movementY`.
    last_at: (f32, f32),
    /// A touch moved beyond the tap slop, or stopped a fling: it is no tap.
    moved: bool,
    /// The mouse is in the window and was the last to move there.
    inside: bool,
}

/// What one input changed, as dispatch needs it.
#[derive(Clone, Copy)]
pub(super) struct Step {
    id: PointerId,
    pointer_type: PointerType,
    is_primary: bool,
    buttons: Buttons,
    /// The button pressed or released, for `button`. The input's pointer
    /// events, its boundary events and its capture events all report it, as
    /// the oracle shows; `None` (the web's -1) for a move.
    changed: Option<MouseButton>,
    first_down: bool,
    /// An up that leaves no button pressed: `pointerup`, not `pointermove`.
    last_up: bool,
    x: f32,
    y: f32,
    modifiers: Modifiers,
    pressure: Option<f32>,
    /// How far a move went since the pointer's last input, in whole pixels.
    movement: Point,
    /// The click count: of a mouse press or release, or of a tap.
    detail: u32,
    /// Its events report the point (0, 0), as those of a touch that became a
    /// pan do.
    pointless: bool,
}

/// `movementX` and `movementY`: the difference of the two points in whole
/// pixels, as pinned Chromium 147 reports it (`pointer-movement-v1`).
fn movement(from: (f32, f32), to: (f32, f32)) -> Point {
    let step = |from: f32, to: f32| f64::from(to.floor()) - f64::from(from.floor());
    Point::new(step(from.0, to.0), step(from.1, to.1))
}

impl Step {
    fn mouse_like(&self) -> bool {
        self.pointer_type != PointerType::Touch
    }
}

impl Document {
    /// Dispatch one input from a pointing device, as Chromium does: pointer
    /// events, then compatibility mouse events for a mouse or pen, then the
    /// release's click. See the module documentation of `pointer_dispatch`
    /// for the order.
    pub fn dispatch_pointer_input(&self, input: PointerInput) -> Result<(), Error> {
        if !input.x.is_finite() || !input.y.is_finite() {
            return Err(Error::InvalidArgument("pointer coordinates must be finite"));
        }
        let input = self.control_click(input);
        // A running drag takes the mouse: its moves are drag steps and its
        // release drops (drag_drop.rs).
        if input.pointer_type == PointerType::Mouse && self.drag_active() {
            return self.dispatch_during_drag(&input);
        }
        if self.popup_pointer(&input)? {
            return Ok(());
        }
        self.page_pointer_input(input)
    }

    /// [`dispatch_pointer_input`](Self::dispatch_pointer_input) for the page
    /// under an open popup.
    pub(crate) fn page_pointer_input(&self, input: PointerInput) -> Result<(), Error> {
        match input.kind {
            PointerInputKind::Leave => return self.dispatch_window_leave(&input),
            PointerInputKind::ReleaseMissed => return self.dispatch_missed_release(&input),
            _ => {}
        }
        let mut spent = false;
        let touch = input.pointer_type == PointerType::Touch;
        if touch && self.follow_touch(&input, &mut spent)? {
            return Ok(());
        }
        let moves = touch && input.kind == PointerInputKind::Move;
        self.dispatch_input_step(input, false, spent)?;
        if moves {
            self.begin_touch_pan()?;
        }
        Ok(())
    }

    /// One input for the page. `for_pan` cancels a touch that began to pan;
    /// its events have no point. A `spent` touch stopped a fling.
    pub(super) fn dispatch_input_step(
        &self,
        input: PointerInput,
        for_pan: bool,
        spent: bool,
    ) -> Result<(), Error> {
        let mut step = self.record_pointer_input(&input)?;
        if for_pan {
            // The events of its end say button 0, not -1.
            step.pointless = true;
            step.changed = Some(MouseButton::Main);
        }
        if spent {
            self.update_pointer(step.id, |pointer| pointer.moved = true)?;
        }
        let step = self.count_clicks(&input, step)?;
        // A press of a mouse or pen, or a touch's release, is a user
        // activation (HTML's activation-triggering input events).
        let touch = input.pointer_type == PointerType::Touch;
        if (input.kind == PointerInputKind::Down && !touch)
            || (input.kind == PointerInputKind::Up && touch)
        {
            self.inner.dialog_events.note_user_activation();
        }
        let kind = match input.kind {
            PointerInputKind::Down => PointerEventKind::Down,
            PointerInputKind::Up => PointerEventKind::Up,
            PointerInputKind::Move => PointerEventKind::Move,
            PointerInputKind::Cancel
            | PointerInputKind::Leave
            | PointerInputKind::ReleaseMissed => PointerEventKind::Cancel,
        };
        self.let_go_of_closed_range(step.id.engine(), step.modifiers)?;
        let update = self.with_engine_mut(|engine| {
            if touch {
                engine.note_touch_pointer(step.id.engine());
            }
            let with = |key| step.modifiers.contains(key);
            let jumps = engine.scroll_bar_jumps_with(with(Modifiers::SHIFT), with(Modifiers::ALT));
            engine.set_scroll_bar_jump(jumps);
            engine.pointer_event_with_buttons(
                step.id.engine(),
                kind,
                step.x,
                step.y,
                step.buttons.bits(),
            )
        })?;
        if update.scroll_bar == ScrollBarInput::Moved {
            return Ok(());
        }
        // A press on a scroll bar moves the focus and does nothing else to
        // the page.
        let on_scroll_bar = update.scroll_bar == ScrollBarInput::Pressed;
        self.dispatch_crossing(&step, &update)?;
        // A boundary or capture listener can destroy the target, and a move
        // outside the page without a press has none. There is then no element
        // to send the rest of the step to.
        let Some(target) = self.live_target(update.target)? else {
            // A held button still selects and scrolls.
            match input.kind {
                PointerInputKind::Move => {
                    self.drag_text(step.x, step.y)?;
                    self.drag_page_text(step.x, step.y)?;
                    self.drag_list_box(step.y)?;
                }
                kind => self.end_press(&step, kind)?,
            }
            self.apply_range_drag(&update, step.modifiers)?;
            return self.finish_pointer(&step, input.kind, None, &update);
        };
        if step.pointer_type == PointerType::Touch && step.first_down {
            // Chromium's implicit touch capture is set before `pointerdown`
            // is dispatched, so its listeners can release it
            // (`PointerEventManager::SendTouchPointerEvent`).
            self.with_engine_mut(|engine| engine.set_pointer_capture(step.id.engine(), target))?;
        }
        let name = match input.kind {
            PointerInputKind::Down if step.first_down => "pointerdown",
            PointerInputKind::Up if step.last_up => "pointerup",
            PointerInputKind::Cancel => "pointercancel",
            _ => "pointermove",
        };
        // Light dismiss runs before a trusted press or release is dispatched.
        if name == "pointerdown" || name == "pointerup" {
            self.light_dismiss_popovers(target, name == "pointerdown")?;
            if !self.target_is_live(target)? {
                self.end_press(&step, input.kind)?;
                return self.finish_pointer(&step, input.kind, None, &update);
            }
        }
        // A listener can remove the target, so its path is read first.
        let path = self.target_path(target)?;
        let event = self.pointer_event(&step, name, target, step.changed, step.is_primary)?;
        self.dispatch_to(target, &event)?;
        let mut prevented = event.default_prevented();
        if step.first_down && prevented {
            self.update_pointer(step.id, |pointer| pointer.suppress_mouse = true)?;
        }
        let suppressed = self.pointer_suppresses_mouse(step.id)?;
        if step.mouse_like() && !suppressed {
            let mouse_name = match input.kind {
                PointerInputKind::Down => Some("mousedown"),
                PointerInputKind::Up => Some("mouseup"),
                PointerInputKind::Move => Some("mousemove"),
                _ => None,
            };
            if let Some(mouse_name) = mouse_name {
                let mouse_target = self.surviving_target(&path)?;
                let mouse = self.mouse_event(&step, mouse_name, mouse_target, step.changed)?;
                self.dispatch_to(mouse_target, &mouse)?;
                prevented |= mouse.default_prevented();
                // Focus is `mousedown`'s default action: a cancelled or
                // suppressed `mousedown` leaves it (sample-canvas gap 16).
                let drag_source = match (input.kind, step.changed) {
                    (PointerInputKind::Down, Some(MouseButton::Main))
                        if step.first_down && !mouse.default_prevented() && !on_scroll_bar =>
                    {
                        self.draggable_source(self.surviving_target(&path)?)?
                    }
                    _ => None,
                };
                if let Some(source) = drag_source {
                    // A press on a draggable element focuses but selects no
                    // text: moving it drags (drag_drop.rs). A control in it
                    // that uses the press itself keeps it.
                    let point = (step.x, step.y);
                    self.press_focus(self.surviving_target(&path)?, step.x, step.y)?;
                    let pressed = self.surviving_target(&path)?;
                    if !self.press_native_control(pressed, point, step.modifiers)? {
                        self.arm_drag(source, point, step.buttons);
                    }
                } else if on_scroll_bar && !mouse.default_prevented() {
                    self.press_focus(self.surviving_target(&path)?, step.x, step.y)?;
                } else if input.kind == PointerInputKind::Down && !mouse.default_prevented() {
                    self.press_focus(self.surviving_target(&path)?, step.x, step.y)?;
                    // A press in a link selects no text, even in one that
                    // doesn't drag (default-drag-v1, `draggable_false_link`).
                    if !self.in_link(self.surviving_target(&path)?)? {
                        self.press_page_text(
                            self.surviving_target(&path)?,
                            (step.x, step.y),
                            step.detail,
                            step.modifiers,
                            step.changed,
                        )?;
                    }
                    // A press on the page's selection may drag it.
                    if step.changed == Some(MouseButton::Main)
                        && step.mouse_like()
                        && self.with_engine(|engine| engine.pressing_page_selection())?
                    {
                        let pressed = self.surviving_target(&path)?;
                        self.arm_selection_drag(pressed, (step.x, step.y), step.buttons);
                    }
                    if step.changed == Some(MouseButton::Main) {
                        let pressed = self.surviving_target(&path)?;
                        let point = (step.x, step.y);
                        self.press_text(pressed, point, step.detail, step.modifiers)?;
                        self.press_native_control(pressed, point, step.modifiers)?;
                    }
                }
            }
        }
        match input.kind {
            PointerInputKind::Move => {
                if step.mouse_like() && self.maybe_start_drag(step.x, step.y, step.modifiers)? {
                    self.release_text()?;
                    self.release_page_text()?;
                    return Ok(());
                }
                self.drag_text(step.x, step.y)?;
                self.drag_page_text(step.x, step.y)?;
                self.drag_list_box(step.y)?;
            }
            kind => self.end_press(&step, kind)?,
        }
        if CONTEXTMENU_ON_PRESS
            && step.mouse_like()
            && input.kind == PointerInputKind::Down
            && step.changed == Some(MouseButton::Secondary)
        {
            self.dispatch_contextmenu(&step)?;
        }
        if !prevented {
            if input.kind == PointerInputKind::Down {
                self.with_engine_mut(|engine| {
                    engine.capture_range_drag(step.id.engine());
                    Ok(())
                })?;
            }
            self.apply_range_drag(&update, step.modifiers)?;
        } else if input.kind == PointerInputKind::Down
            && step.changed == Some(MouseButton::Main)
            && step.mouse_like()
        {
            // Taking hold of a slider's thumb is `mousedown`'s default action.
            self.with_engine_mut(|engine| {
                engine.forget_range_drag(step.id.engine());
                Ok(())
            })?;
        }
        let target = self.surviving_target(&path)?;
        self.finish_pointer(&step, input.kind, Some(target), &update)
    }

    /// The main button's release, or a cancel, ends what its press began, also
    /// where no element is left to get the event.
    fn end_press(&self, step: &Step, kind: PointerInputKind) -> Result<(), Error> {
        let released = kind == PointerInputKind::Up && step.changed == Some(MouseButton::Main);
        if !released && kind != PointerInputKind::Cancel {
            return Ok(());
        }
        self.disarm_drag();
        if released {
            self.release_text()?;
            self.release_native_control()?;
        } else {
            self.with_engine_mut(|engine| {
                engine.cancel_text_press();
                Ok(())
            })?;
            // A list box keeps and tells what the press chose
            // (pointer-leave-v1, `list-release-missed`).
            self.release_list_box()?;
        }
        self.release_page_text()
    }

    /// A mouse input while a drag runs: a move is a drag step, the last
    /// button's release drops, a cancel cancels, and leaving the window
    /// leaves the element the drag was over.
    fn dispatch_during_drag(&self, input: &PointerInput) -> Result<(), Error> {
        if input.kind == PointerInputKind::Leave {
            return self.drag_left_window();
        }
        let step = self.record_pointer_input(input)?;
        match input.kind {
            PointerInputKind::Move => self.drag_step(step.x, step.y, step.buttons, step.modifiers),
            PointerInputKind::Up if step.last_up => {
                self.drag_step_if_moved(step.x, step.y, step.buttons, step.modifiers)?;
                self.forget_mouse_after_drag()?;
                self.end_drag(false)
            }
            PointerInputKind::Cancel | PointerInputKind::ReleaseMissed => {
                self.forget_mouse_after_drag()?;
                self.end_drag(true)
            }
            _ => Ok(()),
        }
    }

    /// The drag's pointer is cancelled for the page: `pointercancel` at the
    /// source, its point and buttons zero as pinned Chromium 147 sends it,
    /// and no boundary event.
    pub(crate) fn cancel_mouse_for_drag(&self, source: NodeHandle) -> Result<(), Error> {
        let step = Step {
            id: PointerId::MOUSE,
            pointer_type: PointerType::Mouse,
            is_primary: true,
            buttons: Buttons::NONE,
            changed: None,
            first_down: false,
            last_up: false,
            x: 0.0,
            y: 0.0,
            modifiers: Modifiers::NONE,
            pressure: None,
            movement: Point::default(),
            detail: 0,
            pointless: false,
        };
        // A `dragstart` listener can destroy the element it starts at.
        if self.target_is_live(source)? {
            let cancel = self.pointer_event(&step, "pointercancel", source, None, true)?;
            self.dispatch_to(source, &cancel)?;
        }
        self.with_engine_mut(|engine| {
            engine.forget_pointer(PointerId::MOUSE.engine());
            Ok(())
        })
    }

    /// The drag ended: the mouse starts again with no button held.
    fn forget_mouse_after_drag(&self) -> Result<(), Error> {
        self.inner
            .pointers
            .try_borrow_mut()
            .map_err(|_| Error::ReentrantMutation)?
            .pointers
            .remove(&PointerId::MOUSE);
        self.with_engine_mut(|engine| {
            engine.forget_pointer(PointerId::MOUSE.engine());
            Ok(())
        })
    }

    /// Whether `node` is live and connected. A removed node's handle is stale.
    fn is_in_document(&self, node: NodeHandle) -> Result<bool, Error> {
        self.with_engine(|engine| engine.is_connected(node).unwrap_or(false))
    }

    /// `target`, unless a listener destroyed it since it was found.
    fn live_target(&self, target: Option<NodeHandle>) -> Result<Option<NodeHandle>, Error> {
        Ok(match target {
            Some(target) if self.target_is_live(target)? => Some(target),
            _ => None,
        })
    }

    /// `target` and its ancestors, innermost first.
    fn target_path(&self, target: NodeHandle) -> Result<Vec<NodeHandle>, Error> {
        self.with_engine(|engine| {
            let mut path = vec![target];
            let mut node = target;
            while let Some(parent) = engine.parent(node)? {
                path.push(parent);
                node = parent;
            }
            Ok::<_, div_engine::EngineError>(path)
        })?
        .map_err(Into::into)
    }

    /// The innermost node of `path` still in the document, where Chromium
    /// sends the rest of a pointer step after a listener removes its target
    /// (`PointerEventManager::SendMousePointerEvent`,
    /// `MouseEventManager::HandleRemoveSubtree`).
    fn surviving_target(&self, path: &[NodeHandle]) -> Result<NodeHandle, Error> {
        self.with_engine(|engine| {
            path.iter()
                .copied()
                .find(|&node| engine.is_connected(node).unwrap_or(false))
                .unwrap_or_else(|| engine.root())
        })
    }

    /// Update the pointer's buttons for `input` and describe the step.
    fn record_pointer_input(&self, input: &PointerInput) -> Result<Step, Error> {
        let mut state = self
            .inner
            .pointers
            .try_borrow_mut()
            .map_err(|_| Error::ReentrantMutation)?;
        let now = state.epoch.elapsed();
        let other_touch = state.pointers.iter().any(|(id, pointer)| {
            *id != input.pointer_id && pointer.pointer_type == PointerType::Touch
        });
        let pointer = state
            .pointers
            .entry(input.pointer_id)
            .or_insert(ActivePointer {
                pointer_type: input.pointer_type,
                buttons: Buttons::NONE,
                // The mouse is always primary; the first active touch is.
                is_primary: input.pointer_type != PointerType::Touch || !other_touch,
                suppress_mouse: false,
                down_at: (input.x, input.y),
                down_time: now,
                last_at: (input.x, input.y),
                moved: false,
                inside: true,
            });
        pointer.pointer_type = input.pointer_type;
        pointer.inside = true;
        let before = pointer.buttons;
        let (after, changed) = match input.kind {
            PointerInputKind::Down => (before.with(Buttons::of(input.button)), Some(input.button)),
            PointerInputKind::Up => (
                before.without(Buttons::of(input.button)),
                Some(input.button),
            ),
            PointerInputKind::Cancel | PointerInputKind::ReleaseMissed => (Buttons::NONE, None),
            PointerInputKind::Move | PointerInputKind::Leave => (before, None),
        };
        let first_down = input.kind == PointerInputKind::Down && before.is_empty();
        if first_down {
            pointer.suppress_mouse = false;
            pointer.down_at = (input.x, input.y);
            pointer.down_time = now;
            pointer.moved = false;
        }
        if !before.is_empty()
            && (input.x - pointer.down_at.0).hypot(input.y - pointer.down_at.1) > TAP_SLOP
        {
            pointer.moved = true;
        }
        pointer.buttons = after;
        let last = std::mem::replace(&mut pointer.last_at, (input.x, input.y));
        Ok(Step {
            movement: if input.kind == PointerInputKind::Move {
                movement(last, (input.x, input.y))
            } else {
                Point::default()
            },
            id: input.pointer_id,
            pointer_type: input.pointer_type,
            is_primary: pointer.is_primary,
            buttons: after,
            changed,
            first_down,
            last_up: input.kind == PointerInputKind::Up && after.is_empty(),
            x: input.x,
            y: input.y,
            modifiers: input.modifiers,
            pressure: input.pressure,
            // A touch's tap count is known when it lifts (finish_pointer).
            detail: match (input.pointer_type, input.kind) {
                (PointerType::Touch, PointerInputKind::Up) => input.click_count.unwrap_or(0),
                _ => 0,
            },
            pointless: false,
        })
    }

    /// The click count of a mouse or pen input: its own, or the document's
    /// counter's. Every such input reaches the counter, because a move can
    /// end a series on Windows.
    fn count_clicks(&self, input: &PointerInput, mut step: Step) -> Result<Step, Error> {
        if !step.mouse_like() {
            return Ok(step);
        }
        let scale = self.with_engine(|engine| engine.viewport().device_scale_factor())?;
        let mut state = self
            .inner
            .pointers
            .try_borrow_mut()
            .map_err(|_| Error::ReentrantMutation)?;
        let time = state.epoch.elapsed();
        let counted = state.clicks.count(ClickInput {
            kind: input.kind,
            button: input.button,
            buttons_held: !step.buttons.is_empty(),
            modifiers: input.modifiers,
            x: f64::from(input.x) * scale,
            y: f64::from(input.y) * scale,
            time,
        });
        step.detail = match input.kind {
            PointerInputKind::Down | PointerInputKind::Up => input.click_count.unwrap_or(counted),
            _ => 0,
        };
        Ok(step)
    }

    /// Use `settings` for the document's click counter from the next input
    /// on. The native runtime reads the platform's before each input.
    pub(crate) fn set_double_click_settings(
        &self,
        settings: DoubleClickSettings,
    ) -> Result<(), Error> {
        self.inner
            .pointers
            .try_borrow_mut()
            .map_err(|_| Error::ReentrantMutation)?
            .clicks
            .set_settings(settings);
        Ok(())
    }

    fn update_pointer(
        &self,
        id: PointerId,
        change: impl FnOnce(&mut ActivePointer),
    ) -> Result<(), Error> {
        let mut state = self
            .inner
            .pointers
            .try_borrow_mut()
            .map_err(|_| Error::ReentrantMutation)?;
        if let Some(pointer) = state.pointers.get_mut(&id) {
            change(pointer);
        }
        Ok(())
    }

    fn pointer_suppresses_mouse(&self, id: PointerId) -> Result<bool, Error> {
        Ok(self
            .inner
            .pointers
            .try_borrow()
            .map_err(|_| Error::ReentrantMutation)?
            .pointers
            .get(&id)
            .is_some_and(|pointer| pointer.suppress_mouse))
    }

    /// The nearest common inclusive ancestor of `a` and `b`, or `b` when
    /// they share none.
    fn common_ancestor(&self, a: NodeHandle, b: NodeHandle) -> Result<NodeHandle, Error> {
        self.with_engine(|engine| {
            let mut ancestors = Vec::new();
            let mut node = Some(a);
            while let Some(current) = node {
                ancestors.push(current);
                node = engine.parent(current)?;
            }
            let mut node = Some(b);
            while let Some(current) = node {
                if ancestors.contains(&current) {
                    return Ok(current);
                }
                node = engine.parent(current)?;
            }
            Ok::<_, div_engine::EngineError>(b)
        })?
        .map_err(Into::into)
    }

    /// The release's capture end, clicks and rehover, and a lifted touch's
    /// leave and tap.
    fn finish_pointer(
        &self,
        step: &Step,
        kind: PointerInputKind,
        target: Option<NodeHandle>,
        update: &PointerUpdate,
    ) -> Result<(), Error> {
        let ends =
            (kind == PointerInputKind::Up && step.last_up) || kind == PointerInputKind::Cancel;
        let lost = self.with_engine_mut(|engine| {
            Ok(if ends {
                engine.end_pointer_capture(step.id.engine())
            } else {
                engine.end_thumb_capture(step.id.engine())
            })
        })?;
        let capture_ended = !lost.is_empty();
        self.dispatch_capture_changes(step, &lost)?;
        let touch = step.pointer_type == PointerType::Touch;
        if kind == PointerInputKind::Up && !touch {
            if let (Some(target), Some(button), Some(pressed)) =
                (target, step.changed, update.pressed)
            {
                // Chromium sends no click once the pressed element has left
                // the document (`MouseEventManager::HandleRemoveSubtree`).
                if self.is_in_document(pressed)? {
                    // A mouse release clicks the pressed element when they
                    // match and it can be activated; otherwise the nearest
                    // common inclusive ancestor of the press and release
                    // targets (UI Events, `click`).
                    let click_target = match update.activation {
                        Some(activation) => Some(activation),
                        None => match self.live_target(Some(target))? {
                            Some(target) => Some(self.common_ancestor(pressed, target)?),
                            None => None,
                        },
                    };
                    if let Some(click_target) = click_target {
                        self.dispatch_release_clicks(step, button, click_target)?;
                    }
                }
            }
        }
        // An idle middle release and a secondary release wait for the
        // next move. A middle drag that scrolled rehovers on release.
        let left_scroll_bar = update.scroll_bar == ScrollBarInput::Released
            && matches!(
                step.changed,
                Some(MouseButton::Main | MouseButton::Auxiliary)
            );
        if kind == PointerInputKind::Up && !touch && (capture_ended || left_scroll_bar) {
            let (id, x, y) = (step.id.engine(), step.x, step.y);
            let update = self.with_engine_mut(|engine| {
                if left_scroll_bar {
                    engine.pointer_left_scroll_bar(id, x, y)
                } else {
                    engine.pointer_rehover(id, x, y)
                }
            })?;
            // Outside the page, with another button held, this is a leave, and
            // it says that none is (pointer-leave-v1, `range-two-buttons`).
            let buttons = update.target.map_or(Buttons::NONE, |_| step.buttons);
            // They name the button that came up when a capture ends
            // (pointer-events-v1, `capture`), and none after a scroll bar
            // (scroll-bar-v1, `release-over-content`).
            let boundary = Step {
                buttons,
                changed: step.changed.filter(|_| !left_scroll_bar),
                ..*step
            };
            self.dispatch_boundaries(&boundary, &update, true, true)?;
        }
        if kind == PointerInputKind::Up
            && !touch
            && step.changed == Some(MouseButton::Secondary)
            && !CONTEXTMENU_ON_PRESS
        {
            self.dispatch_contextmenu(step)?;
        }
        if touch && ends {
            let leave =
                self.with_engine_mut(|engine| Ok(engine.pointer_leave(step.id.engine())))?;
            self.dispatch_boundaries(step, &leave, true, false)?;
            let (tapped, suppressed, count) = {
                let mut state = self
                    .inner
                    .pointers
                    .try_borrow_mut()
                    .map_err(|_| Error::ReentrantMutation)?;
                let pointer = state.pointers.remove(&step.id);
                let tapped = kind == PointerInputKind::Up && pointer.is_some_and(|p| !p.moved);
                // A touch that moved beyond the tap slop is no tap, and the
                // next tap starts a new series. No oracle scenario covers
                // this.
                let count = match pointer {
                    _ if !tapped => {
                        state.taps.reset();
                        0
                    }
                    _ if step.detail > 0 => step.detail,
                    Some(pointer) => {
                        let now = state.epoch.elapsed();
                        let down = (f64::from(pointer.down_at.0), f64::from(pointer.down_at.1));
                        state.taps.tap(down, pointer.down_time, now)
                    }
                    None => 1,
                };
                (
                    tapped,
                    pointer.is_some_and(|pointer| pointer.suppress_mouse),
                    count,
                )
            };
            self.with_engine_mut(|engine| {
                engine.forget_pointer(step.id.engine());
                Ok(())
            })?;
            if tapped {
                let tap = Step {
                    detail: count,
                    ..*step
                };
                // A tap whose pressed element left the document still clicks
                // what remains under the finger, as pinned Chromium 147 does.
                let activation = match update.pressed {
                    Some(pressed) if self.is_in_document(pressed)? => update.activation,
                    _ => target,
                };
                self.dispatch_tap(&tap, activation, suppressed)?;
            }
        }
        if ends && !touch {
            self.update_pointer(step.id, |pointer| pointer.suppress_mouse = false)?;
        }
        Ok(())
    }

    /// `click` for the main button and `auxclick` for another, on release.
    fn dispatch_release_clicks(
        &self,
        step: &Step,
        button: MouseButton,
        target: NodeHandle,
    ) -> Result<(), Error> {
        if button == MouseButton::Main {
            let click = self.pointer_event(step, "click", target, Some(button), false)?;
            self.dispatch_click(target, &click)?;
            return self.dispatch_double_click(step, target);
        }
        if self.inner.control_click.get() {
            return Ok(());
        }
        let auxclick = self.pointer_event(step, "auxclick", target, Some(button), false)?;
        self.dispatch_to(target, &auxclick)
    }

    /// `contextmenu` for the secondary button, sent to what is under the
    /// pointer when it is sent: not the press target, nor the common
    /// ancestor `auxclick` goes to. Pinned Windows Chromium 147 sends it on
    /// release, after `auxclick`, to the element the release lands on
    /// (`tests/fidelity/fixtures/contextmenu-v1/chromium-windows.json`);
    /// elsewhere it follows the press, and Div hit-tests the same way then.
    /// `contextmenu` from the keyboard, with `button` -1 and no buttons. At
    /// a focused text control it points at the caret at the start of the
    /// selection, halfway down; at another focused element, at the middle
    /// of its box; with nothing focused, at (1, 1) and what is hit there.
    /// Pinned Windows Chromium 147 truncates the point to whole pixels.
    pub(crate) fn dispatch_keyboard_contextmenu(&self, modifiers: Modifiers) -> Result<(), Error> {
        let body = self.inner.body;
        let (target, x, y) = self.with_engine_mut(|engine| {
            let focused = engine.focused().filter(|focused| *focused != body);
            let Some(focused) = focused else {
                let target = engine.hit_test(1.0, 1.0)?.unwrap_or(body);
                return Ok((target, 1.0, 1.0));
            };
            if let Some((left, top, _, height)) = engine.selection_start_client_rect(focused)? {
                return Ok((focused, left.floor(), (top + height / 2.0).floor()));
            }
            let point = engine.bounds(focused)?.map_or((0.0, 0.0), |rect| {
                (
                    (rect.x + rect.width / 2.0).floor(),
                    (rect.y + rect.height / 2.0).floor(),
                )
            });
            Ok((focused, point.0, point.1))
        })?;
        let step = Step {
            id: PointerId::MOUSE,
            pointer_type: PointerType::Mouse,
            is_primary: true,
            buttons: Buttons::NONE,
            changed: None,
            first_down: false,
            last_up: false,
            x,
            y,
            modifiers,
            pressure: None,
            movement: Point::default(),
            detail: 0,
            pointless: false,
        };
        let menu = self.pointer_event(&step, "contextmenu", target, None, false)?;
        self.dispatch_field_menu(target, &menu, step.changed.is_some())
    }

    fn dispatch_contextmenu(&self, step: &Step) -> Result<(), Error> {
        let target = self.with_engine_mut(|engine| {
            // Where a capture lasts, as with the main button still held, the
            // captor gets it (pointer-leave-v1, `captured-secondary-first-up`).
            if let Some(captor) = engine.pointer_capture(step.id.engine()) {
                return Ok(captor);
            }
            Ok(engine
                .hit_test(step.x, step.y)?
                .unwrap_or_else(|| engine.root_element()))
        })?;
        let menu = self.pointer_event(step, "contextmenu", target, step.changed, false)?;
        self.dispatch_field_menu(target, &menu, step.changed.is_some())
    }

    /// A tap's compatibility mouse events, sent through the mouse as
    /// Chromium's gesture tap does: boundary events, `mousemove`,
    /// `mousedown` (whose default focuses), `mouseup`, then `click` with the
    /// touch's id.
    fn dispatch_tap(
        &self,
        step: &Step,
        activation: Option<NodeHandle>,
        suppressed: bool,
    ) -> Result<(), Error> {
        // The tap moves the mouse's hover, but the mouse rests elsewhere:
        // content that moves now leaves it (`hover.json`, `after_tap`).
        self.update_pointer(PointerId::MOUSE, |mouse| mouse.inside = false)?;
        let mouse = PointerId::MOUSE.engine();
        let mouse_step = Step {
            id: PointerId::MOUSE,
            pointer_type: PointerType::Mouse,
            is_primary: true,
            buttons: Buttons::NONE,
            changed: Some(MouseButton::Main),
            first_down: false,
            last_up: false,
            ..*step
        };
        if !suppressed {
            let update = self.with_engine_mut(|engine| {
                engine.pointer_event_with_buttons(mouse, PointerEventKind::Move, step.x, step.y, 0)
            })?;
            self.dispatch_boundaries(&mouse_step, &update, false, true)?;
            if let Some(target) = self.live_target(update.target)? {
                let event = self.mouse_event(&mouse_step, "mousemove", target, None)?;
                self.dispatch_to(target, &event)?;
            }
            let update = self.with_engine_mut(|engine| {
                engine.pointer_event_with_buttons(mouse, PointerEventKind::Down, step.x, step.y, 1)
            })?;
            if let Some(target) = update.target {
                let pressed = Step {
                    buttons: Buttons::PRIMARY,
                    ..mouse_step
                };
                let event =
                    self.mouse_event(&pressed, "mousedown", target, Some(MouseButton::Main))?;
                self.dispatch_to(target, &event)?;
                if !event.default_prevented() {
                    self.press_focus(target, step.x, step.y)?;
                    self.press_text(target, (step.x, step.y), step.detail, step.modifiers)?;
                    self.release_text()?;
                    self.press_native_control(target, (step.x, step.y), step.modifiers)?;
                    self.release_native_control()?;
                }
            }
            let update = self.with_engine_mut(|engine| {
                engine.pointer_event_with_buttons(mouse, PointerEventKind::Up, step.x, step.y, 0)
            })?;
            if let Some(target) = update.target {
                let event =
                    self.mouse_event(&mouse_step, "mouseup", target, Some(MouseButton::Main))?;
                self.dispatch_to(target, &event)?;
            }
        }
        if let Some(target) = self.live_target(activation)? {
            let tap = Step {
                buttons: Buttons::NONE,
                ..*step
            };
            let click =
                self.pointer_event(&tap, "click", target, Some(MouseButton::Main), false)?;
            self.dispatch_click(target, &click)?;
            self.dispatch_double_click(&tap, target)?;
        }
        Ok(())
    }

    /// `dblclick` after a main-button `click` whose count is 2, at the
    /// click's target, as Chromium follows such a trusted click.
    fn dispatch_double_click(&self, step: &Step, target: NodeHandle) -> Result<(), Error> {
        // The `click` listener can remove its target.
        if step.detail != 2 || !self.is_in_document(target)? {
            return Ok(());
        }
        let event = self.mouse_event(step, "dblclick", target, Some(MouseButton::Main))?;
        self.dispatch_to(target, &event)
    }

    /// The pressed buttons came up unseen: `lostpointercapture` and a held
    /// range's `change`, but no `pointerup` and no `click`, as pinned Chromium
    /// 147 does when a move comes without the button that is held
    /// (pointer-leave-v1, `captured-release-missed`, `range-release-missed`).
    fn dispatch_missed_release(&self, input: &PointerInput) -> Result<(), Error> {
        let held = |pointer: &ActivePointer| !pointer.buttons.is_empty();
        let pressed = {
            let state = self.inner.pointers.try_borrow();
            let state = state.map_err(|_| Error::ReentrantMutation)?;
            state.pointers.get(&input.pointer_id).is_some_and(held)
        };
        if !pressed {
            return Ok(());
        }
        let step = self.record_pointer_input(input)?;
        self.update_pointer(step.id, |pointer| pointer.suppress_mouse = false)?;
        let update =
            self.with_engine_mut(|engine| Ok(engine.pointer_release_missed(step.id.engine())))?;
        self.dispatch_capture_changes(&step, &update.capture_changes)?;
        self.apply_range_drag(&update, step.modifiers)?;
        self.end_press(&step, PointerInputKind::Cancel)
    }

    /// The pointer left the window: `pointerout` and `pointerleave` along
    /// its hover path, then the mouse's, as Blink's
    /// `EventHandler::HandleMouseLeaveEvent` sends them. The press survives.
    /// A pointer that stays with the page, as during a drag, leaves nothing.
    pub(crate) fn dispatch_window_leave(&self, input: &PointerInput) -> Result<(), Error> {
        if self.with_engine(|engine| engine.pointer_stays(input.pointer_id.engine()))? {
            return Ok(());
        }
        let (is_primary, buttons) = self
            .inner
            .pointers
            .try_borrow()
            .map_err(|_| Error::ReentrantMutation)?
            .pointers
            .get(&input.pointer_id)
            .map_or((true, Buttons::NONE), |pointer| {
                (pointer.is_primary, pointer.buttons)
            });
        let step = Step {
            id: input.pointer_id,
            pointer_type: input.pointer_type,
            is_primary,
            buttons,
            changed: None,
            first_down: false,
            last_up: false,
            x: input.x,
            y: input.y,
            modifiers: input.modifiers,
            pressure: input.pressure,
            movement: Point::default(),
            detail: 0,
            pointless: false,
        };
        self.update_pointer(input.pointer_id, |pointer| pointer.inside = false)?;
        let step = self.count_clicks(input, step)?;
        let update =
            self.with_engine_mut(|engine| Ok(engine.pointer_leave(input.pointer_id.engine())))?;
        self.dispatch_boundaries(&step, &update, true, step.mouse_like())
    }

    /// The mouse as it rests in the window, if it does.
    pub(super) fn resting_mouse(&self) -> Result<Option<Step>, Error> {
        let state = self
            .inner
            .pointers
            .try_borrow()
            .map_err(|_| Error::ReentrantMutation)?;
        Ok(state
            .pointers
            .get(&PointerId::MOUSE)
            .filter(|mouse| mouse.inside)
            .map(|mouse| Step {
                id: PointerId::MOUSE,
                pointer_type: mouse.pointer_type,
                is_primary: true,
                buttons: mouse.buttons,
                changed: None,
                first_down: false,
                last_up: false,
                x: mouse.last_at.0,
                y: mouse.last_at.1,
                modifiers: Modifiers::NONE,
                pressure: None,
                movement: Point::default(),
                detail: 0,
                pointless: false,
            }))
    }

    /// Hit-test a resting pointer again and send what it left and entered.
    /// Whether that was anything.
    pub(super) fn rehover(&self, step: &Step) -> Result<bool, Error> {
        self.let_go_of_closed_range(step.id.engine(), step.modifiers)?;
        let update = self.with_engine_mut(|engine| {
            engine.pointer_content_moved(step.id.engine(), step.x, step.y)
        })?;
        self.dispatch_crossing(step, &update)?;
        Ok(!update.capture_changes.is_empty()
            || !update.left.is_empty()
            || !update.entered.is_empty()
            || update.previous_target != update.target)
    }

    /// The capture that an event ended or began, and the boundaries it
    /// crossed. `gotpointercapture` comes between the pointer's boundary
    /// events and the mouse's (pointer-leave-v1, `capture-set-outside`).
    fn dispatch_crossing(&self, step: &Step, update: &PointerUpdate) -> Result<(), Error> {
        let (lost, got): (Vec<_>, Vec<_>) = update
            .capture_changes
            .iter()
            .partition(|change| matches!(change, CaptureChange::Lost(_)));
        self.dispatch_capture_changes(step, &lost)?;
        self.dispatch_boundaries(step, update, true, false)?;
        self.dispatch_capture_changes(step, &got)?;
        self.dispatch_boundaries(step, update, false, step.mouse_like())
    }

    fn dispatch_capture_changes(
        &self,
        step: &Step,
        changes: &[CaptureChange],
    ) -> Result<(), Error> {
        for change in changes {
            let (name, node) = match *change {
                CaptureChange::Lost(node) => ("lostpointercapture", node),
                CaptureChange::Got(node) => ("gotpointercapture", node),
            };
            if !self.target_is_live(node)? {
                continue;
            }
            let event = self.pointer_event(step, name, node, step.changed, step.is_primary)?;
            self.dispatch_to(node, &event)?;
        }
        Ok(())
    }

    /// `out`, `leave`, `over` and `enter` for the pointer and, when asked,
    /// for the mouse. An element that a listener destroys on the way gets no
    /// further event; the others still do.
    fn dispatch_boundaries(
        &self,
        step: &Step,
        update: &PointerUpdate,
        pointer: bool,
        mouse: bool,
    ) -> Result<(), Error> {
        let changed = update.previous_target != update.target;
        for (prefix, enabled) in [("pointer", pointer), ("mouse", mouse)] {
            if !enabled {
                continue;
            }
            let event = |name: &str, node| -> Result<Event, Error> {
                let name = format!("{prefix}{name}");
                if prefix == "pointer" {
                    self.pointer_event(step, &name, node, step.changed, step.is_primary)
                } else {
                    self.mouse_event(step, &name, node, None)
                }
            };
            if changed {
                if let Some(previous) = update.previous_target {
                    if self.is_in_document(previous)? {
                        self.dispatch_to(previous, &event("out", previous)?)?;
                    }
                }
            }
            for &node in &update.left {
                if !self.target_is_live(node)? {
                    continue;
                }
                let leave = event("leave", node)?;
                leave.set_phase(EventPhase::Target);
                self.invoke(node, node, &leave, None)?;
            }
            if changed {
                if let Some(target) = self.live_target(update.target)? {
                    self.dispatch_to(target, &event("over", target)?)?;
                }
            }
            for &node in &update.entered {
                if !self.target_is_live(node)? {
                    continue;
                }
                let enter = event("enter", node)?;
                enter.set_phase(EventPhase::Target);
                self.invoke(node, node, &enter, None)?;
            }
        }
        Ok(())
    }

    fn mouse_info(
        &self,
        step: &Step,
        name: &str,
        node: NodeHandle,
        button: Option<MouseButton>,
    ) -> Result<MouseInfo, Error> {
        let (x, y) = if step.pointless {
            (0.0, 0.0)
        } else {
            (step.x, step.y)
        };
        let (offset_x, offset_y) = self.with_engine_mut(|engine| engine.local_point(node, x, y))?;
        let client = Point::new(f64::from(x), f64::from(y));
        let (button, buttons) = self.told_buttons(button, step.buttons);
        Ok(MouseInfo {
            button,
            buttons,
            client,
            offset: Point::new(f64::from(offset_x), f64::from(offset_y)),
            screen: client,
            // Only the two move events report it (`pointer-movement-v1`).
            movement: match name {
                "pointermove" | "mousemove" => step.movement,
                _ => Point::default(),
            },
            modifiers: step.modifiers,
            detail: match name {
                "mousedown" | "mouseup" | "click" | "auxclick" | "dblclick" => step.detail,
                _ => 0,
            },
        })
    }

    fn pointer_event(
        &self,
        step: &Step,
        name: &str,
        node: NodeHandle,
        button: Option<MouseButton>,
        is_primary: bool,
    ) -> Result<Event, Error> {
        let mouse = self.mouse_info(step, name, node, button)?;
        Ok(Event::from_pointer_info(
            name,
            PointerInfo::new(mouse, step.id, step.pointer_type, is_primary, step.pressure),
        ))
    }

    /// A compatibility mouse event: its `button` is the changed button, or
    /// 0 when none changed.
    fn mouse_event(
        &self,
        step: &Step,
        name: &str,
        node: NodeHandle,
        button: Option<MouseButton>,
    ) -> Result<Event, Error> {
        let mouse = self.mouse_info(step, name, node, Some(button.unwrap_or(MouseButton::Main)))?;
        Ok(Event::from_mouse_info(name, step.id.engine(), mouse))
    }
}
