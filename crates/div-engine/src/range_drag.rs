//! What a pointer does to an `<input type="range">`.
//!
//! The middle of the thumb follows the pointer, so the thumb's own width is no
//! part of the way it goes (native-popups-v1 `range_click` and `range_drag`,
//! touch-and-caret-v1 `range_horizontal`). The lowest value is on the left, or
//! on the right where the text runs from right to left (HTML Standard,
//! rendering, "The input element as a range control").
//!
//! A press beside the thumb brings the thumb there. A press on the thumb takes
//! hold of it and changes nothing until the pointer moves.

use div_dom::FormControlRole;

use crate::interaction::{CaptureChange, PointerEventKind};
use crate::{Engine, EngineError, NodeHandle, PointerUpdate};

/// The width and the height of the thumb, in CSS pixels, as the painter draws
/// it.
const THUMB_SIZE: f64 = 16.0;

/// The main button among the DOM's `buttons` bits.
const MAIN_BUTTON: u16 = 1;

/// A range whose thumb a pointer holds.
#[derive(Debug, Clone)]
pub(crate) struct RangeDrag {
    range: NodeHandle,
    /// The value at the press. The release reports a `change` only when the
    /// value is another one.
    value: String,
}

/// Where a point is on a range.
struct RangePoint {
    /// The value there: 0 is the lowest and 1 the highest.
    fraction: f64,
    /// Whether the point is on the thumb.
    on_thumb: bool,
}

impl Engine {
    /// Follow a pointer event that `update` describes. `before` and `now` are
    /// the pressed buttons before and after it. Only the main button takes
    /// hold of a thumb, and other buttons don't let it go.
    pub(crate) fn follow_range_drag(
        &mut self,
        pointer_id: u64,
        kind: PointerEventKind,
        (x, y): (f32, f32),
        (before, now): (u16, u16),
        update: &mut PointerUpdate,
    ) -> Result<(), EngineError> {
        let held = now & MAIN_BUTTON != 0;
        match kind {
            PointerEventKind::Down => {
                // A press whose release was missed starts again.
                let pressed = held && (before & MAIN_BUTTON == 0 || now == MAIN_BUTTON);
                let Some(range) = update.target.filter(|_| pressed) else {
                    return Ok(());
                };
                self.pointers.range_drags.remove(&pointer_id);
                if !self.is_open_range(range) {
                    return Ok(());
                }
                let value = self.control_value(range)?.unwrap_or_default();
                let point = self.range_point(range, x, y)?;
                self.pointers
                    .range_drags
                    .insert(pointer_id, RangeDrag { range, value });
                update.range_value = point
                    .filter(|point| !point.on_thumb)
                    .map(|point| (range, point.fraction));
            }
            PointerEventKind::Move => {
                let drag = self.pointers.range_drags.get(&pointer_id);
                if let Some(range) = drag.map(|drag| drag.range) {
                    if self.is_open_range(range) {
                        update.range_value = self
                            .range_point(range, x, y)?
                            .map(|point| (range, point.fraction));
                    }
                }
            }
            PointerEventKind::Up if !held => {
                update.range_change = self.end_range_drag(pointer_id);
            }
            PointerEventKind::Up => {}
            PointerEventKind::Cancel => self.forget_range_drag(pointer_id),
        }
        Ok(())
    }

    /// The thumb that a press just took hold of keeps the pointer: the range
    /// gets its events until the release, also outside the window
    /// (pointer-leave-v1, `pressed-range`).
    pub fn capture_range_drag(&mut self, pointer_id: u64) {
        if self.pointers.thumb_captures.contains_key(&pointer_id) {
            return;
        }
        if let Some(drag) = self.pointers.range_drags.get(&pointer_id) {
            let range = drag.range;
            self.pointers.thumb_captures.insert(pointer_id, range);
            self.pointers.pending_capture.insert(pointer_id, range);
        }
    }

    /// Whether the pointer's capture is that of the thumb `handle` has. The
    /// page doesn't see it in `hasPointerCapture`, as in Chromium 147.
    pub(crate) fn thumb_has_capture(&self, pointer_id: u64, handle: NodeHandle) -> bool {
        self.pointers.thumb_captures.get(&pointer_id) == Some(&handle)
    }

    /// The capture of a thumb ends when the main button lets go of it, also
    /// while another button is held (pointer-leave-v1, `range-two-buttons`).
    /// Reports the `lostpointercapture` to fire.
    pub fn end_thumb_capture(&mut self, pointer_id: u64) -> Vec<CaptureChange> {
        if self.pointers.range_drags.contains_key(&pointer_id) {
            return Vec::new();
        }
        let thumb = self.pointers.thumb_captures.remove(&pointer_id);
        if thumb.is_none() || self.pointers.pending_capture.get(&pointer_id) != thumb.as_ref() {
            return Vec::new();
        }
        self.end_pointer_capture(pointer_id)
    }

    /// Whether the pointer holds the thumb of a range that a script disabled
    /// or removed since: [`Self::end_closed_range_drag`] is due.
    pub fn holds_closed_range(&self, pointer_id: u64) -> bool {
        self.pointers
            .thumb_captures
            .get(&pointer_id)
            .is_some_and(|&range| {
                !self.is_open_range(range) || !self.is_connected(range).unwrap_or(false)
            })
    }

    /// A range that was disabled or removed lets go of the pointer, whose next
    /// event reports the lost capture. Returns the range when it has another
    /// value than at the press, for the `change` that comes first
    /// (pointer-leave-v1, `range-disabled`).
    pub fn end_closed_range_drag(&mut self, pointer_id: u64) -> Option<NodeHandle> {
        if !self.holds_closed_range(pointer_id) {
            return None;
        }
        let thumb = self.pointers.thumb_captures.remove(&pointer_id);
        if self.pointers.pending_capture.get(&pointer_id) == thumb.as_ref() {
            self.pointers.pending_capture.remove(&pointer_id);
        }
        let RangeDrag { range, value } = self.pointers.range_drags.remove(&pointer_id)?;
        let now = self.control_value(range).ok()?.unwrap_or_default();
        (now != value).then_some(range)
    }

    /// Let go of the thumb that the pointer holds. The range, if it has
    /// another value than at the press.
    pub(crate) fn end_range_drag(&mut self, pointer_id: u64) -> Option<NodeHandle> {
        let RangeDrag { range, value } = self.pointers.range_drags.remove(&pointer_id)?;
        let now = self.control_value(range).ok()?.unwrap_or_default();
        (self.is_open_range(range) && now != value).then_some(range)
    }

    /// Let go of the thumb that the pointer holds, without a `change`. The
    /// caller does so when a listener cancelled the press.
    pub fn forget_range_drag(&mut self, pointer_id: u64) {
        self.pointers.range_drags.remove(&pointer_id);
    }

    /// Whether the node is still a range, and not a disabled one.
    fn is_open_range(&self, handle: NodeHandle) -> bool {
        self.resolve(handle).is_ok()
            && self
                .controls
                .get(&handle.index)
                .is_some_and(|control| control.role == FormControlRole::Range)
            && !self.is_disabled(handle)
    }

    /// Where a point of the viewport is on a range. `None` where the range has
    /// no box or no room for its thumb to move.
    fn range_point(
        &mut self,
        range: NodeHandle,
        x: f32,
        y: f32,
    ) -> Result<Option<RangePoint>, EngineError> {
        let node = self.resolve(range)?;
        self.update()?;
        let size = self
            .reveal_fragment(node)
            .map(|fragment| (fragment.size.width.to_f32(), fragment.size.height.to_f32()));
        let inverse = self
            .hit_map()
            .worlds
            .get(&node)
            .and_then(|world| world.inverse());
        let (Some((width, height)), Some(inverse)) = (size, inverse) else {
            return Ok(None);
        };
        let (x, y) = self.device_point(x, y);
        let (x, y) = inverse.project_point(x, y);
        let css = |device: f32| self.css_px(f64::from(device));
        let (x, y, width, height) = (css(x), css(y), css(width), css(height));
        let way = width - THUMB_SIZE;
        if way <= 0.0 {
            return Ok(None);
        }
        let mirrored = self.computed_style(range)?.direction == div_style::Direction::Rtl;
        let from_left = |fraction: f64| {
            if mirrored {
                1.0 - fraction
            } else {
                fraction
            }
        };
        let half = THUMB_SIZE / 2.0;
        let thumb = half + way * from_left(self.range_position(range)?);
        Ok(Some(RangePoint {
            fraction: from_left(((x - half) / way).clamp(0.0, 1.0)),
            on_thumb: (x - thumb).abs() <= half && (y - height / 2.0).abs() <= half,
        }))
    }

    /// Set a range to the value at `fraction` of its way from the lowest value
    /// to the highest, on the nearest of its steps. Returns whether its value
    /// changed.
    pub fn set_range_fraction(
        &mut self,
        handle: NodeHandle,
        fraction: f64,
    ) -> Result<bool, EngineError> {
        self.resolve(handle)?;
        if !fraction.is_finite() {
            return Err(EngineError::InvalidInput("range fraction must be finite"));
        }
        if !self.controls.contains_key(&handle.index) {
            return Err(EngineError::NotAControl);
        }
        if !self.is_open_range(handle) {
            return Ok(false);
        }
        match self.range_number_at(handle, fraction.clamp(0.0, 1.0))? {
            Some(value) => self.set_field_number(handle, Some(value)),
            None => Ok(false),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ViewportMetrics;
    use div_dom::ElementTag;

    const SIZE: &str = "display: block; width: 116px; height: 20px";

    /// A range 116 pixels wide at the left edge, so that its thumb goes 100
    /// pixels, from 0 to 10.
    fn page(attributes: &[(&str, &str)]) -> (Engine, NodeHandle) {
        let viewport = ViewportMetrics::from_logical_size(400.0, 300.0, 1.0).unwrap();
        let mut engine = Engine::new(viewport).unwrap();
        let root = engine.root();
        let range = engine.create_native_element(ElementTag::Input).unwrap();
        engine.append_child(root, range).unwrap();
        engine.set_attribute(range, "type", "range").unwrap();
        for (name, value) in [("min", "0"), ("max", "10"), ("style", SIZE)]
            .iter()
            .chain(attributes)
        {
            engine.set_attribute(range, *name, *value).unwrap();
        }
        (engine, range)
    }

    fn value(engine: &Engine, range: NodeHandle) -> String {
        engine.control_value(range).unwrap().unwrap()
    }

    /// Send one pointer event and do what it asks for. Returns whether the
    /// value changed and whether a `change` follows.
    fn send(engine: &mut Engine, kind: PointerEventKind, x: f32, buttons: u16) -> (bool, bool) {
        let update = engine
            .pointer_event_with_buttons(1, kind, x, 10.0, buttons)
            .unwrap();
        let changed = update
            .range_value
            .is_some_and(|(range, fraction)| engine.set_range_fraction(range, fraction).unwrap());
        (changed, update.range_change.is_some())
    }

    use PointerEventKind::{Down, Move, Up};

    // native-popups-v1 `range_click` and `range_drag`: the same range with
    // its left edge at 10.
    #[test]
    fn the_middle_of_the_thumb_goes_to_the_pointer() {
        let (mut engine, range) = page(&[]);
        assert_eq!(value(&engine, range), "5");
        assert_eq!(send(&mut engine, Down, 28.0, 1), (true, false));
        assert_eq!(value(&engine, range), "2");
        assert_eq!(send(&mut engine, Up, 28.0, 0), (false, true));
        assert_eq!(send(&mut engine, Down, 68.0, 1), (true, false));
        assert_eq!(value(&engine, range), "6");
        assert_eq!(send(&mut engine, Move, 69.0, 1), (false, false));
        assert_eq!(send(&mut engine, Move, 88.0, 1), (true, false));
        assert_eq!(value(&engine, range), "8");
        assert_eq!(send(&mut engine, Move, 390.0, 1), (true, false));
        assert_eq!(value(&engine, range), "10");
        assert_eq!(send(&mut engine, Up, 390.0, 0), (false, true));
    }

    #[test]
    fn a_press_on_the_thumb_changes_nothing() {
        let (mut engine, range) = page(&[]);
        // The thumb is at 50 to 66, with its middle at 58.
        for x in [51.0, 58.0, 65.0] {
            assert_eq!(send(&mut engine, Down, x, 1), (false, false), "{x}");
            assert_eq!(send(&mut engine, Up, x, 0), (false, false), "{x}");
        }
        assert_eq!(value(&engine, range), "5");
        // It still moves with the pointer, and back is no change.
        assert_eq!(send(&mut engine, Down, 58.0, 1), (false, false));
        assert_eq!(send(&mut engine, Move, 78.0, 1), (true, false));
        assert_eq!(send(&mut engine, Move, 58.0, 1), (true, false));
        assert_eq!(send(&mut engine, Up, 58.0, 0), (false, false));
    }

    #[test]
    fn only_the_main_button_moves_the_thumb() {
        let (mut engine, range) = page(&[]);
        for button in [2, 4] {
            assert_eq!(send(&mut engine, Down, 28.0, button), (false, false));
            assert_eq!(send(&mut engine, Move, 38.0, button), (false, false));
            assert_eq!(send(&mut engine, Up, 38.0, 0), (false, false));
        }
        assert_eq!(value(&engine, range), "5");
        // Another button in between ends nothing.
        send(&mut engine, Down, 28.0, 1);
        assert_eq!(send(&mut engine, Down, 28.0, 3), (false, false));
        assert_eq!(send(&mut engine, Up, 28.0, 1), (false, false));
        assert_eq!(send(&mut engine, Move, 88.0, 1), (true, false));
        assert_eq!(send(&mut engine, Up, 88.0, 0), (false, true));
        assert_eq!(value(&engine, range), "8");
    }

    // HTML Standard, rendering: the lowest value is on the right side where
    // `direction` is `rtl`.
    #[test]
    fn right_to_left_starts_on_the_right() {
        let (mut engine, range) = page(&[]);
        engine
            .set_attribute(range, "style", &format!("{SIZE}; direction: rtl"))
            .unwrap();
        send(&mut engine, Down, 28.0, 1);
        assert_eq!(value(&engine, range), "8");
        send(&mut engine, Move, 88.0, 1);
        assert_eq!(value(&engine, range), "2");
        send(&mut engine, Move, 0.0, 1);
        assert_eq!(value(&engine, range), "10");
        send(&mut engine, Up, 0.0, 0);
    }

    // HTML Standard, "Range state": the value is on a step and not above the
    // highest value, which need not be on one itself.
    #[test]
    fn the_value_stays_on_a_step() {
        let (mut engine, range) = page(&[("step", "4")]);
        engine.set_range_fraction(range, 1.0).unwrap();
        assert_eq!(value(&engine, range), "8");
        engine.set_attribute(range, "step", "any").unwrap();
        engine.set_range_fraction(range, 0.6).unwrap();
        assert_eq!(value(&engine, range), "6");
        engine.set_range_fraction(range, 0.123).unwrap();
        assert_eq!(value(&engine, range), "1.23");
    }

    #[test]
    fn a_disabled_range_or_a_cancelled_press_does_not_move() {
        let (mut engine, range) = page(&[]);
        send(&mut engine, Down, 28.0, 1);
        engine.forget_range_drag(1);
        assert_eq!(send(&mut engine, Move, 88.0, 1), (false, false));
        assert_eq!(send(&mut engine, Up, 88.0, 0), (false, false));
        assert_eq!(value(&engine, range), "2");
        engine.set_attribute(range, "disabled", "").unwrap();
        assert_eq!(send(&mut engine, Down, 88.0, 1), (false, false));
        assert_eq!(send(&mut engine, Up, 88.0, 0), (false, false));
        assert_eq!(value(&engine, range), "2");
    }
}
