//! Slider: a value, or several in order, chosen along a track.
//!
//! It follows the WAI-ARIA Authoring Practices "Slider" and "Slider
//! (Multi-Thumb)" patterns:
//!
//! - each thumb is a focusable `slider` with `aria-valuenow`,
//!   `aria-valuemin`, `aria-valuemax` and, when vertical,
//!   `aria-orientation`; its minimum and maximum are those its neighbours
//!   leave it;
//! - Right and Up add a step, Left and Down take one away; Page Up and Page
//!   Down move by a larger step; Home and End go to the thumb's minimum and
//!   maximum. In right-to-left text Left and Right swap;
//! - the thumbs keep their order in the Tab sequence.
//!
//! Values are rounded to the nearest step from the minimum, and halfway to
//! the larger one, as HTML's range input rounds
//! (<https://html.spec.whatwg.org/multipage/input.html#range-state-(type=range)>).
//!
//! A press on the track moves the nearest thumb there and focuses it, and
//! the thumb follows the pointer until it is released, wherever it goes. The
//! thumb stays inside the track: its left edge is on the track's at the
//! minimum and its right edge at the maximum.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use div::prelude::{create_effect, current_document, Element, Event, Signal, WeakElement};
use div::FocusOptions;

use super::controllable::{Controllable, OnChange};
use super::keys::{Held, Key};
use super::roving_focus::{is_primary_press, listen, set_attribute, Direction};
use crate::bool_prop::{BoolProp, Disabled};
use crate::css::set;
use crate::Orientation;

/// How a [`SliderState`] starts.
#[derive(Clone)]
pub struct SliderOptions {
    /// The values in ascending order, one per thumb, held by the caller
    /// (controlled), or `None`.
    pub value: Option<Signal<Vec<f64>>>,
    /// The values it starts with when uncontrolled.
    pub default_value: Vec<f64>,
    /// Called with the values each time one changes.
    pub on_value_change: Option<OnChange<Vec<f64>>>,
    /// Called with the values when a key or the end of a drag settles them.
    pub on_value_commit: Option<OnChange<Vec<f64>>>,
    /// The smallest value.
    pub min: f64,
    /// The largest value.
    pub max: f64,
    /// The distance between two values. Not above 0 is taken as 1.
    pub step: f64,
    /// How many steps Page Up and Page Down move.
    pub page_steps: u32,
    /// How many steps two thumbs stay apart.
    pub min_steps_between: u32,
    /// The track's direction. A vertical slider grows upwards.
    pub orientation: Orientation,
    /// The text direction. A horizontal slider grows towards its end.
    pub dir: Direction,
    /// The thumbs take no focus and do not move.
    pub disabled: bool,
    /// The name each value is submitted under in a form.
    pub name: Option<String>,
}

impl Default for SliderOptions {
    fn default() -> Self {
        Self {
            value: None,
            default_value: vec![0.0],
            on_value_change: None,
            on_value_commit: None,
            min: 0.0,
            max: 100.0,
            step: 1.0,
            page_steps: 10,
            min_steps_between: 0,
            orientation: Orientation::Horizontal,
            dir: Direction::Ltr,
            disabled: false,
            name: None,
        }
    }
}

/// The values a slider can have.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Scale {
    min: f64,
    max: f64,
    step: f64,
    /// The decimals a value is written with: the larger of the step's and
    /// the minimum's.
    decimals: usize,
}

impl Scale {
    fn new(min: f64, max: f64, step: f64) -> Self {
        let step = if step > 0.0 && step.is_finite() {
            step
        } else {
            1.0
        };
        Self {
            min,
            max: max.max(min),
            step,
            decimals: decimals(step).max(decimals(min)),
        }
    }

    /// The nearest value the slider can have.
    fn snap(&self, value: f64) -> f64 {
        let last = ((self.max - self.min) / self.step + 1e-9).floor();
        let steps = ((value - self.min) / self.step + 0.5 + 1e-9).floor();
        self.round(self.min + steps.clamp(0.0, last) * self.step)
    }

    fn round(&self, value: f64) -> f64 {
        format!("{value:.*}", self.decimals)
            .parse()
            .unwrap_or(value)
    }

    /// Where `value` is between the minimum and the maximum, 0 to 100.
    fn percent(&self, value: f64) -> f64 {
        if self.max > self.min {
            ((value - self.min) / (self.max - self.min) * 100.0).clamp(0.0, 100.0)
        } else {
            0.0
        }
    }
}

/// The digits after the point in the shortest decimal form of `value`.
fn decimals(value: f64) -> usize {
    let text = value.to_string();
    text.split_once('.')
        .map_or(0, |(_, fraction)| fraction.len())
}

struct Slider {
    values: Controllable<Vec<f64>>,
    on_commit: Option<OnChange<Vec<f64>>>,
    scale: Scale,
    page_steps: u32,
    min_steps_between: u32,
    orientation: Orientation,
    dir: Direction,
    disabled: Disabled,
    name: Option<String>,
    thumbs: RefCell<Vec<WeakElement>>,
    /// The thumb the pointer is dragging.
    dragged: Cell<Option<usize>>,
    /// Whether the press focuses the thumb by itself.
    native_focus: Cell<bool>,
    /// The thumb that a press on the track focused, without a focus ring.
    quiet_focus: Cell<Option<usize>>,
}

/// The state of one slider, shared by its parts. Clones share it.
#[derive(Clone)]
pub struct SliderState {
    slider: Rc<Slider>,
}

impl SliderState {
    /// A new slider.
    #[track_caller]
    pub fn new(options: SliderOptions) -> Self {
        let scale = Scale::new(options.min, options.max, options.step);
        let values = match options.value {
            Some(signal) => {
                Controllable::controlled_for("Slider", "value", signal, options.on_value_change)
            }
            None => {
                let default = options.default_value.iter().map(|value| scale.snap(*value));
                Controllable::uncontrolled(default.collect(), options.on_value_change)
            }
        };
        Self {
            slider: Rc::new(Slider {
                values,
                on_commit: options.on_value_commit,
                scale,
                page_steps: options.page_steps,
                min_steps_between: options.min_steps_between,
                orientation: options.orientation,
                dir: options.dir,
                disabled: Disabled::new(options.disabled),
                name: options.name,
                thumbs: RefCell::new(Vec::new()),
                dragged: Cell::new(None),
                native_focus: Cell::new(false),
                quiet_focus: Cell::new(None),
            }),
        }
    }

    /// The values, one per thumb. Inside an effect, the effect reruns when
    /// they change.
    pub fn value(&self) -> Vec<f64> {
        self.slider.values.get()
    }

    /// The track's direction.
    pub fn orientation(&self) -> Orientation {
        self.slider.orientation
    }

    /// Whether the slider is disabled. Inside an effect, the effect reruns
    /// when that changes.
    pub fn disabled(&self) -> bool {
        self.slider.disabled.get()
    }

    /// Disable the slider while `disabled` is true, or the option is, for as
    /// long as the component that calls this is there.
    pub fn disable_while(&self, disabled: impl Into<BoolProp>) {
        self.slider.disabled.add(disabled.into());
    }

    /// Move the thumb `index` to `value`, or as near as the step, the limits
    /// and the thumbs beside it let it.
    pub fn set_thumb(&self, index: usize, value: f64) {
        let mut values = self.value();
        let Some((min, max)) = self.limits(&values, index) else {
            return;
        };
        let scale = &self.slider.scale;
        values[index] = scale.snap(value).clamp(min, max.max(min));
        self.slider.values.set(values);
    }

    /// The smallest and the largest value the thumb `index` can have.
    fn limits(&self, values: &[f64], index: usize) -> Option<(f64, f64)> {
        let scale = &self.slider.scale;
        let gap = f64::from(self.slider.min_steps_between) * scale.step;
        values.get(index)?;
        let min = match index.checked_sub(1) {
            Some(before) => scale.round(values[before] + gap),
            None => scale.min,
        };
        let max = match values.get(index + 1) {
            Some(after) => scale.round(after - gap),
            None => scale.snap(scale.max),
        };
        Some((min, max))
    }

    fn commit(&self) {
        if let Some(on_commit) = &self.slider.on_commit {
            on_commit(self.value());
        }
    }

    /// The slider's box: it holds the track and the thumbs, and a press
    /// anywhere on it moves a thumb. `position: relative` places the thumbs.
    pub fn root(&self) -> Element {
        let root = self.part("div");
        set(&root, &[("position", "relative")]);
        let state = self.clone();
        let weak = root.downgrade();
        listen(&root, "pointerdown", move |event| {
            if state.slider.disabled.get_untracked() {
                return;
            }
            let Some(root) = weak.upgrade() else {
                return;
            };
            if !is_primary_press(event) {
                return;
            }
            let Some(value) = state.value_at(&root, event) else {
                return;
            };
            let Some(index) = nearest(&state.value(), value) else {
                return;
            };
            state.slider.dragged.set(Some(index));
            if let Some(info) = event.pointer_info() {
                let _ = root.set_pointer_capture(info.pointer_id);
            }
            state.set_thumb(index, value);
            state.press_thumb(index, event);
        });
        // A press on the thumb focuses it; one on the track would take the
        // focus away from it again.
        let state = self.clone();
        listen(&root, "mousedown", move |event| {
            if is_primary_press(event) && !state.slider.native_focus.get() {
                event.prevent_default();
            }
        });
        let state = self.clone();
        let weak = root.downgrade();
        listen(&root, "pointermove", move |event| {
            let (Some(index), Some(root)) = (state.slider.dragged.get(), weak.upgrade()) else {
                return;
            };
            if let Some(value) = state.value_at(&root, event) {
                state.set_thumb(index, value);
            }
        });
        for end in ["pointerup", "pointercancel", "lostpointercapture"] {
            let state = self.clone();
            listen(&root, end, move |_| {
                if state.slider.dragged.take().is_some() {
                    state.commit();
                }
            });
        }
        root
    }

    /// The line the thumbs move along. The caller gives it its size.
    pub fn track(&self) -> Element {
        let track = self.part("div");
        set(&track, &[("position", "relative"), ("overflow", "hidden")]);
        track
    }

    /// The part of the track up to the thumb, or between the first and the
    /// last thumb.
    pub fn range(&self) -> Element {
        let range = self.part("div");
        set(&range, &[("position", "absolute")]);
        let state = self.clone();
        let weak = range.downgrade();
        create_effect(move || {
            let values = state.value();
            let Some(range) = weak.upgrade() else {
                return;
            };
            let scale = &state.slider.scale;
            let start = if values.len() > 1 {
                scale.percent(values[0])
            } else {
                0.0
            };
            let end = values.last().map_or(0.0, |value| scale.percent(*value));
            let (start_edge, end_edge) = state.edges();
            set(
                &range,
                &[
                    (start_edge, &format!("{start}%")),
                    (end_edge, &format!("{}%", 100.0 - end)),
                ],
            );
        });
        range
    }

    /// The thumb `index`. The caller gives it its size and its
    /// `aria-label`.
    pub fn thumb(&self, index: usize) -> Element {
        let thumb = self.part("div");
        set_attribute(&thumb, "role", "slider");
        crate::landmark_parts::role(&thumb, div::AccessibilityRole::Slider);
        set(&thumb, &[("position", "absolute")]);
        if self.slider.orientation == Orientation::Vertical {
            set_attribute(&thumb, "aria-orientation", "vertical");
        }
        self.slider
            .disabled
            .prop()
            .follow(&thumb, |thumb, disabled| {
                if disabled {
                    set_attribute(thumb, "aria-disabled", "true");
                    let _ = thumb.remove_attribute("tabindex");
                } else {
                    let _ = thumb.remove_attribute("aria-disabled");
                    set_attribute(thumb, "tabindex", "0");
                }
            });
        let mut thumbs = self.slider.thumbs.borrow_mut();
        if thumbs.len() <= index {
            thumbs.resize_with(index + 1, || thumb.downgrade());
        }
        thumbs[index] = thumb.downgrade();
        drop(thumbs);

        let input = self.slider.name.as_ref().map(|name| {
            let input = create("input");
            set_attribute(&input, "type", "hidden");
            set_attribute(&input, "name", name);
            set(&input, &[("display", "none")]);
            self.slider
                .disabled
                .prop()
                .attributes(&input, &[("disabled", "")]);
            thumb.append_child(&input).expect("attach the form input");
            input
        });

        let state = self.clone();
        let weak = thumb.downgrade();
        create_effect(move || {
            let values = state.value();
            let (Some(thumb), Some(value)) = (weak.upgrade(), values.get(index)) else {
                return;
            };
            if let Some((min, max)) = state.limits(&values, index) {
                set_attribute(&thumb, "aria-valuemin", &min.to_string());
                set_attribute(&thumb, "aria-valuemax", &max.to_string());
            }
            set_attribute(&thumb, "aria-valuenow", &value.to_string());
            thumb
                .set_accessibility_value(&value.to_string())
                .expect("thumb accessibility value");
            if let Some(input) = &input {
                set_attribute(input, "value", &value.to_string());
            }
            // `percent` along the track, less the same share of the thumb's
            // own size, keeps the thumb inside the track at both ends.
            let percent = state.slider.scale.percent(*value);
            let (edge, _) = state.edges();
            let shift = match (state.slider.orientation, state.slider.dir) {
                (Orientation::Vertical, _) => format!("translateY({percent}%)"),
                (Orientation::Horizontal, Direction::Rtl) => format!("translateX({percent}%)"),
                (Orientation::Horizontal, Direction::Ltr) => format!("translateX({}%)", -percent),
            };
            set(
                &thumb,
                &[(edge, &format!("{percent}%")), ("transform", &shift)],
            );
        });

        let state = self.clone();
        listen(&thumb, "blur", move |_| state.slider.quiet_focus.set(None));
        let state = self.clone();
        listen(&thumb, "keydown", move |event| {
            state.show_focus(index);
            if !state.slider.disabled.get_untracked() {
                state.key(index, event);
            }
        });
        thumb
    }

    fn key(&self, index: usize, event: &Event) {
        let Some(key) = Key::of(event) else {
            return;
        };
        let held = Held::of(event);
        if held.ctrl || held.alt || held.meta {
            return;
        }
        let values = self.value();
        let (Some(&now), Some((min, max))) = (values.get(index), self.limits(&values, index))
        else {
            return;
        };
        let step = self.slider.scale.step;
        let page = step * f64::from(self.slider.page_steps);
        let rtl = self.slider.dir == Direction::Rtl;
        let next = match key {
            Key::ArrowUp => now + step,
            Key::ArrowDown => now - step,
            Key::ArrowRight => now + if rtl { -step } else { step },
            Key::ArrowLeft => now - if rtl { -step } else { step },
            Key::PageUp => now + page,
            Key::PageDown => now - page,
            Key::Home => min,
            Key::End => max,
            _ => return,
        };
        event.prevent_default();
        self.set_thumb(index, next);
        self.commit();
    }

    fn thumb_element(&self, index: usize) -> Option<Element> {
        self.slider
            .thumbs
            .borrow()
            .get(index)
            .and_then(WeakElement::upgrade)
    }

    /// Give the thumb `index` the focus of the press `event`, without a
    /// focus ring, as an `<input type="range">` has it (`press-focus-v1`).
    fn press_thumb(&self, index: usize, event: &Event) {
        let Some(thumb) = self.thumb_element(index) else {
            return;
        };
        // A mouse press on the thumb focuses it by itself.
        let on_thumb = event
            .target()
            .is_some_and(|target| thumb.contains(&target).unwrap_or(false));
        let mouse = event
            .pointer_info()
            .is_none_or(|info| info.pointer_type == div::PointerType::Mouse);
        self.slider.native_focus.set(on_thumb && mouse);
        if on_thumb && mouse || thumb.has_focus().unwrap_or(false) {
            return;
        }
        let focused = thumb.focus_with(FocusOptions {
            prevent_scroll: true,
            focus_visible: Some(false),
        });
        if focused.is_ok() {
            self.slider.quiet_focus.set(Some(index));
        }
    }

    /// Show the focus ring of the thumb `index` once a key goes down, if a
    /// press on the track focused it: an element keeps the `focusVisible` it
    /// was focused with, so it is focused again.
    fn show_focus(&self, index: usize) {
        if self.slider.quiet_focus.get() != Some(index) {
            return;
        }
        if let Some(thumb) = self.thumb_element(index) {
            let _ = thumb.blur();
            let _ = thumb.focus_with(FocusOptions {
                prevent_scroll: true,
                focus_visible: Some(true),
            });
        }
    }

    /// The value under the pointer: the one whose thumb would be centred
    /// there.
    fn value_at(&self, root: &Element, event: &Event) -> Option<f64> {
        let rect = root.bounding_rect().ok().flatten()?;
        let thumb = self.slider.thumbs.borrow().first()?.upgrade()?;
        let thumb = thumb.bounding_rect().ok().flatten()?;
        let (from_start, length, size) = match (self.slider.orientation, self.slider.dir) {
            (Orientation::Vertical, _) => (
                rect.y + rect.height - event.mouse_y,
                rect.height,
                thumb.height,
            ),
            (Orientation::Horizontal, Direction::Ltr) => {
                (event.mouse_x - rect.x, rect.width, thumb.width)
            }
            (Orientation::Horizontal, Direction::Rtl) => {
                (rect.x + rect.width - event.mouse_x, rect.width, thumb.width)
            }
        };
        let room = length - size;
        if room <= 0.0 {
            return None;
        }
        let fraction = f64::from((from_start - size / 2.0) / room).clamp(0.0, 1.0);
        let scale = &self.slider.scale;
        Some(scale.min + fraction * (scale.max - scale.min))
    }

    /// The edges the slider grows from and to.
    fn edges(&self) -> (&'static str, &'static str) {
        match (self.slider.orientation, self.slider.dir) {
            (Orientation::Vertical, _) => ("bottom", "top"),
            (Orientation::Horizontal, Direction::Ltr) => ("left", "right"),
            (Orientation::Horizontal, Direction::Rtl) => ("right", "left"),
        }
    }

    fn part(&self, tag: &str) -> Element {
        let part = create(tag);
        set_attribute(&part, "data-orientation", self.slider.orientation.name());
        self.slider
            .disabled
            .prop()
            .attributes(&part, &[("data-disabled", "")]);
        part
    }
}

/// The thumb nearest to `value`. Of thumbs at the same place, the first one
/// for a smaller value and the last one for a larger one, so that the press
/// can move it.
fn nearest(values: &[f64], value: f64) -> Option<usize> {
    let distance = |index: &usize| (values[*index] - value).abs();
    let closest = (0..values.len()).min_by(|a, b| distance(a).total_cmp(&distance(b)))?;
    if value > values[closest] {
        (0..values.len()).rfind(|index| values[*index] == values[closest])
    } else {
        Some(closest)
    }
}

fn create(tag: &str) -> Element {
    Element::create(&current_document(), tag).expect("create an element")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_value_is_rounded_to_the_nearest_step_and_halfway_up() {
        // HTML, range state: nearest to a step from the minimum, and "the one
        // nearest to positive infinity" of two.
        let scale = Scale::new(1.0, 10.0, 2.0);
        assert_eq!(scale.snap(1.9), 1.0);
        assert_eq!(scale.snap(2.0), 3.0);
        // 10 is not a step from 1: the last value is 9.
        assert_eq!(scale.snap(10.0), 9.0);
        assert_eq!(scale.snap(-5.0), 1.0);
    }

    #[test]
    fn a_decimal_step_gives_decimal_values() {
        let scale = Scale::new(0.0, 1.0, 0.1);
        assert_eq!(scale.snap(0.3).to_string(), "0.3");
        assert_eq!(scale.snap(0.1 + 0.2).to_string(), "0.3");
        assert_eq!(scale.snap(0.7).to_string(), "0.7");
    }

    #[test]
    fn a_thumb_stops_at_its_neighbours() {
        let slider = SliderState::new(SliderOptions {
            default_value: vec![20.0, 60.0],
            min_steps_between: 5,
            ..SliderOptions::default()
        });
        slider.set_thumb(0, 90.0);
        assert_eq!(slider.value(), [55.0, 60.0]);
        slider.set_thumb(1, 0.0);
        assert_eq!(slider.value(), [55.0, 60.0]);
    }

    #[test]
    fn a_press_beside_two_thumbs_at_one_place_takes_the_one_that_can_move() {
        assert_eq!(nearest(&[50.0, 50.0], 70.0), Some(1));
        assert_eq!(nearest(&[50.0, 50.0], 30.0), Some(0));
        assert_eq!(nearest(&[20.0, 80.0], 60.0), Some(1));
        assert_eq!(nearest(&[], 60.0), None);
    }
}
