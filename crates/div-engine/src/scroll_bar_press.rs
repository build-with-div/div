//! What the mouse does on a scroll bar.
//!
//! Recorded in pinned Chromium 147 on Windows and Linux,
//! `tests/fidelity/fixtures/scroll-bar-v1`. The numbers in this file are read
//! off those records:
//!
//! - The thumb keeps the point it was pressed at. On Windows it goes back to
//!   where it was pressed while the pointer is more than eight thicknesses of
//!   the bar beside the bar (`let_go`), and on Linux it never does.
//! - An arrow scrolls by 40 CSS pixels and the track by 87.5% of the
//!   scrollport towards the pointer. Held, both go on after a quarter of a
//!   second with twenty such steps a second (`times`), while the pointer is on
//!   the same arrow, or on the track on the same side of the thumb.
//! - Shift or the Linux middle button brings the thumb to a track press
//!   and holds it.
//! - The bar keeps the pointer until the pressed button comes up. The element
//!   gets the press and the release and nothing between them, and no click.

use div_dom::{NodeId, ScrollBarHighlight, ScrollBarLook, ScrollBarPart};
use div_geometry::{LayoutUnit, PhysicalOffset};
use div_paint::ScrollBar;
use div_style::{Easing, InvalidationClass, ScrollSnapAxis};

use crate::interaction::PointerEventKind;
use crate::{Engine, EngineError, NodeHandle, PointerUpdate};

mod candidates;
mod middle;
mod overlay;
mod thumb_drag;

/// The buttons among the DOM's `buttons` bits.
const MAIN_BUTTON: u16 = 1;
const SECONDARY_BUTTON: u16 = 2;
/// How far an arrow scrolls, in CSS pixels.
const ARROW_STEP: f64 = 40.0;
/// How much of the scrollport a press on the track scrolls by.
const PAGE: f64 = 0.875;
/// How long a part is held before it scrolls on, in milliseconds.
const REPEAT_DELAY_MS: f64 = 250.0;
/// How many steps a held part scrolls in a second.
const REPEATS_PER_SECOND: f64 = 20.0;
/// A frame of a 60 Hz display, in milliseconds: the longest time between two
/// looks at where the thumb is.
const LOOK_MS: f64 = 1000.0 / 60.0;
/// How long the first step takes, in milliseconds, when it is `SHORT_STEP`
/// device pixels long or shorter, and when it is `LONG_STEP` or longer.
const STEP_MS: (f64, f64) = (190.0, 95.0);
const SHORT_STEP: f64 = 130.0;
const LONG_STEP: f64 = 490.0;
/// How far beside its bar the pointer keeps the thumb, in thicknesses of the
/// bar.
const SNAP_BACK: f32 = 8.0;
/// Whether the thumb goes back while the pointer is far beside its bar. With
/// the look of macOS it never does (`mac-scrollbars-v1`).
const SNAPS_BACK: bool = cfg!(target_os = "windows");
/// Whether the thumb has another colour while the pointer is on it. A held
/// part has one everywhere (`colours`), and with the look of macOS the thumb
/// under the pointer has it too (`mac-scrollbars-v1`).
const SHOWS_HOVER: bool = cfg!(target_os = "windows");
/// Whether the secondary button holds the bar. Where its press opens the
/// context menu, the pointer is free again (`secondary-moved`).
const SECONDARY_HOLDS: bool = cfg!(target_os = "windows");

/// What a scroll bar does with a pointer event.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum ScrollBarInput {
    /// Nothing: the event isn't on a scroll bar.
    #[default]
    None,
    /// The press is on a scroll bar. Its element gets it, and it moves the
    /// focus as any other press; it selects nothing and starts no drag.
    Pressed,
    /// A held scroll bar takes the move. No element gets an event.
    Moved,
    /// The release ends a press on a scroll bar. The element that was pressed
    /// gets it, and there is no click.
    Released,
    /// An auxiliary button released without scrolling. The next move
    /// updates hover and clears the bar's active state.
    IdleMiddleRelease,
}

/// What a pointer holds.
#[derive(Debug, Clone, Copy)]
enum Hold {
    /// A middle-button pan, in viewport coordinates.
    Pan { origin: (f32, f32), moving: bool },
    /// The thumb.
    Thumb(thumb_drag::ThumbDrag),
    /// An arrow or the track.
    Step(Step),
    /// A bar that can't scroll, or a part or button that does nothing.
    Nothing,
    /// The bar went away, or the button doesn't hold it. The pointer moves as
    /// if it held none.
    Free,
}

/// A held arrow or track, which scrolls on.
#[derive(Debug, Clone, Copy)]
struct Step {
    part: ScrollBarPart,
    /// How far one step goes, in device pixels; negative towards the start.
    length: f64,
    /// Where the first step leads, which is a snap position in a scroll snap
    /// container.
    first: (f64, f64),
    /// The time of the press. The clock stands still between frames, so it is
    /// at most one before the first frame after it.
    pressed_ms: f64,
    /// Whether a frame has been drawn since.
    seen: bool,
    /// The time up to which it has scrolled on, once it does.
    scrolled_ms: Option<f64>,
    /// The offset along the bar with its fraction, once it scrolls on.
    offset: f64,
    /// Nothing more to do until the pointer moves.
    rests: bool,
}

/// The scroll bar that a pointer holds.
#[derive(Debug, Clone, Copy)]
struct Held {
    pointer_id: u64,
    /// The button that holds it, a bit of the DOM's `buttons`.
    button: u16,
    scroller: NodeHandle,
    /// The element that gets the release.
    element: NodeHandle,
    horizontal: bool,
    hold: Hold,
    /// The pointer, in CSS pixels of the viewport.
    pointer: (f32, f32),
    /// Whether the press has scrolled anything.
    moved: bool,
    /// Whether the element gets the moves: it does once another button came
    /// up (`two-buttons`).
    heard: bool,
}

/// A pressed scroll bar and how the next press is to be taken.
#[derive(Debug, Default)]
pub(crate) struct ScrollBars {
    idle_middle: Option<u64>,
    held: Option<Held>,
    /// The element of a bar that a pointer just let go of, for the release.
    released: Option<(u64, NodeHandle)>,
    /// A press on the track brings the thumb to the pointer.
    jumps: bool,
    /// The user's choice for a press without keys.
    track_jumps: bool,
    overlay: overlay::Overlay,
}

/// A scroll bar at a point.
struct BarAt {
    scroller: NodeId,
    bar: ScrollBar,
    part: ScrollBarPart,
    /// The point in the bar's coordinates.
    point: (f32, f32),
}

impl PointerUpdate {
    /// The update of an event that only a scroll bar gets.
    pub(crate) fn of_scroll_bar(scroll_bar: ScrollBarInput) -> Self {
        Self {
            target: None,
            previous_target: None,
            capture_changes: Vec::new(),
            left: Vec::new(),
            entered: Vec::new(),
            activation: None,
            pressed: None,
            range_value: None,
            range_change: None,
            scroll_bar,
        }
    }
}

impl Engine {
    /// Say whether the next press on the track of a scroll bar brings the
    /// thumb to the pointer, as one with Shift does.
    pub fn set_scroll_bar_jump(&mut self, jumps: bool) {
        self.scroll_bars.jumps = jumps;
    }

    /// Whether a pointer holds a scroll bar.
    pub fn holds_scroll_bar(&self) -> bool {
        self.scroll_bars
            .held
            .is_some_and(|held| !matches!(held.hold, Hold::Free))
    }

    /// The scroll bar of `target`, or of the page, at a point in CSS pixels of
    /// the viewport, as of the latest layout.
    fn scroll_bar_at(&self, target: NodeId, x: f32, y: f32) -> Option<BarAt> {
        self.scroll_bar_candidates(target).find_map(|scroller| {
            let (bars, point) = self.scroll_bars_near(scroller, self.device_point(x, y))?;
            let bars = bars.into_iter().flatten().filter(|bar| bar.shows);
            bars.into_iter().find_map(|bar| {
                let part = bar.part_at(point.0, point.1)?;
                Some(BarAt {
                    scroller,
                    bar,
                    part,
                    point,
                })
            })
        })
    }

    /// Whether a point, in CSS pixels of the viewport, is on a scroll bar of
    /// `target` or of the page.
    pub(crate) fn is_on_scrollbar(&self, target: NodeId, x: f32, y: f32) -> bool {
        self.scroll_bar_at(target, x, y).is_some()
    }

    /// The scroll bars of a node, and a point of the viewport, in device
    /// pixels, in their coordinates.
    fn scroll_bars_near(
        &self,
        scroller: NodeId,
        (x, y): (f32, f32),
    ) -> Option<([Option<ScrollBar>; 2], (f32, f32))> {
        let fragment = self.layout_of(scroller)?.find_scroll_box(scroller)?;
        let is_viewport = fragment.viewport_scrollport.is_some();
        if !is_viewport && fragment.element_scrollbars.is_none() {
            return None;
        }
        let (point, offset) = if is_viewport {
            ((x, y), PhysicalOffset::zero())
        } else {
            let world = self.hit_map().worlds.get(&scroller)?;
            // A box that is only moved is drawn on whole pixels.
            let offset = match world.0.axis_2d {
                Some(axes) if axes.scale == [1.0, 1.0] => PhysicalOffset::new(
                    LayoutUnit::from_f32(axes.translation[0]),
                    LayoutUnit::from_f32(axes.translation[1]),
                ),
                _ => PhysicalOffset::zero(),
            };
            (self.point_in_scroll_box(scroller, fragment, x, y)?, offset)
        };
        Some((
            div_paint::scroll_bars(&self.document, fragment, offset),
            point,
        ))
    }

    /// The bar that is held, and the pointer in its coordinates.
    fn held_scroll_bar(&self, held: &Held) -> Option<(ScrollBar, (f32, f32))> {
        let scroller = self.resolve(held.scroller).ok()?;
        if !self.node_is_connected(scroller) {
            return None;
        }
        // A held bar follows whole device pixels (`turned` at 1.5).
        let (x, y) = self.device_point(held.pointer.0, held.pointer.1);
        let whole = |at: f32| (at + 0.01).floor();
        let (bars, point) = self.scroll_bars_near(scroller, (whole(x), whole(y)))?;
        let bar = bars
            .into_iter()
            .flatten()
            .find(|bar| bar.horizontal == held.horizontal)?;
        Some((bar, point))
    }

    /// Follow a pointer event before it is routed. `before` and `now` are the
    /// pressed buttons before and after it.
    pub(crate) fn follow_scroll_bar(
        &mut self,
        pointer_id: u64,
        kind: PointerEventKind,
        (x, y): (f32, f32),
        (before, now): (u16, u16),
    ) -> Result<ScrollBarInput, EngineError> {
        self.scroll_bars.released = None;
        self.clear_idle_middle(pointer_id);
        // Only a move moves the thumb (`uneven` at 1.5).
        let to = (kind == PointerEventKind::Move).then_some((x, y));
        let holds = self.scroll_bars.held.map(|held| held.pointer_id) == Some(pointer_id)
            && self.follow_held_scroll_bar(to)?;
        if holds {
            // The page gets no capture that it asked for at the press.
            self.pointers.pending_capture.remove(&pointer_id);
        }
        match kind {
            PointerEventKind::Down => {
                if self.pointers.touches.contains(&pointer_id) {
                    return Ok(ScrollBarInput::None);
                }
                if self.scroll_bars.held.is_some() {
                    return Ok(if holds {
                        ScrollBarInput::Pressed
                    } else {
                        ScrollBarInput::None
                    });
                }
                let target = self.hit_test(x, y)?.unwrap_or_else(|| self.root_element());
                let node = self.resolve(target)?;
                let Some(at) = self.scroll_bar_at(node, x, y) else {
                    return Ok(ScrollBarInput::None);
                };
                // A host that doesn't say which button it is has only one.
                let new = now & !before;
                let button = if new == 0 { now } else { new };
                self.press_scroll_bar(pointer_id, button, &at, (x, y))?;
                Ok(ScrollBarInput::Pressed)
            }
            PointerEventKind::Move => Ok(match self.scroll_bars.held {
                Some(held) if holds && !held.heard => ScrollBarInput::Moved,
                _ => ScrollBarInput::None,
            }),
            PointerEventKind::Up => {
                let Some(held) = &mut self.scroll_bars.held else {
                    return Ok(ScrollBarInput::None);
                };
                if held.pointer_id != pointer_id {
                    return Ok(ScrollBarInput::None);
                }
                held.heard = true;
                let held = *held;
                // A click needs a press and a release beside the bar.
                let ends = holds || self.is_on_bar_of(&held, (x, y))?;
                if now & held.button == 0 {
                    self.release_scroll_bar()?;
                }
                Ok(if ends {
                    held.release_input()
                } else {
                    ScrollBarInput::None
                })
            }
            PointerEventKind::Cancel => {
                self.forget_scroll_bar(pointer_id);
                Ok(ScrollBarInput::None)
            }
        }
    }

    /// Whether a point is on the bar that was pressed.
    fn is_on_bar_of(&mut self, held: &Held, (x, y): (f32, f32)) -> Result<bool, EngineError> {
        let Some(target) = self.hit_test(x, y)? else {
            return Ok(false);
        };
        let at = self.scroll_bar_at(self.resolve(target)?, x, y);
        Ok(at.is_some_and(|at| {
            self.node_handle(at.scroller) == Some(held.scroller)
                && at.bar.horizontal == held.horizontal
        }))
    }

    /// The element that gets the events of a pointer that holds a scroll bar,
    /// or that just let go of one.
    pub(crate) fn scroll_bar_target(&self, pointer_id: u64) -> Option<NodeHandle> {
        let bars = &self.scroll_bars;
        let held = bars.held.filter(|held| !matches!(held.hold, Hold::Free));
        held.map(|held| (held.pointer_id, held.element))
            .or(bars.released)
            .filter(|&(pointer, element)| {
                let node = self.resolve(element);
                pointer == pointer_id && node.is_ok_and(|node| self.node_is_connected(node))
            })
            .map(|(_, element)| element)
    }

    /// After an event is routed to `target`: show the part that the pointer
    /// is on or holds.
    pub(crate) fn after_scroll_bar_input(
        &mut self,
        pointer_id: u64,
        (x, y): (f32, f32),
        target: Option<NodeHandle>,
    ) {
        self.scroll_bars.released = None;
        if self.holds_scroll_bar() || self.pointers.touches.contains(&pointer_id) {
            return;
        }
        let look = self.document.scroll_bar_look();
        let on = target
            .filter(|_| SHOWS_HOVER || look != ScrollBarLook::Fluent)
            .and_then(|target| self.resolve(target).ok())
            .and_then(|node| self.scroll_bar_at(node, x, y));
        if look.is_overlay() {
            self.mouse_over_overlay_bar(target.map(|_| (x, y)), on.as_ref());
        }
        let on = on.filter(|at| at.part == ScrollBarPart::Thumb);
        self.highlight_scroll_bar(on.map(|at| ScrollBarHighlight {
            node: at.scroller,
            horizontal: at.bar.horizontal,
            part: at.part,
        }));
    }

    /// Draw a part as used, and no other one.
    pub(crate) fn highlight_scroll_bar(&mut self, part: Option<ScrollBarHighlight>) {
        let before = std::mem::replace(&mut self.document.scroll_bar_highlight, part);
        if before == part {
            return;
        }
        for changed in [before, part].into_iter().flatten() {
            self.mark_dirty_node(InvalidationClass::Paint, changed.node);
        }
    }

    /// A button takes hold of a scroll bar.
    fn press_scroll_bar(
        &mut self,
        pointer_id: u64,
        button: u16,
        at: &BarAt,
        pointer: (f32, f32),
    ) -> Result<(), EngineError> {
        let Some(scroller) = self.node_handle(at.scroller) else {
            return Ok(());
        };
        let element = if at.scroller == self.document.root() {
            self.root_element()
        } else {
            scroller
        };
        let mut held = Held {
            pointer_id,
            button,
            scroller,
            element,
            horizontal: at.bar.horizontal,
            hold: Hold::Nothing,
            pointer,
            moved: false,
            heard: false,
        };
        let middle_drag = held.middle_drag();
        if button & MAIN_BUTTON == 0 && !middle_drag {
            if at.bar.scrolls() {
                held.start_middle_pan(at.part, self.document.zoom());
            }
            if button & SECONDARY_BUTTON != 0 && !SECONDARY_HOLDS {
                held.hold = Hold::Free;
            }
            self.scroll_bars.held = Some(held);
            return Ok(());
        }
        self.stop_fling();
        let mut part = at.part;
        let jumps = std::mem::take(&mut self.scroll_bars.jumps);
        if at.bar.scrolls() {
            let on_track = matches!(part, ScrollBarPart::TrackBefore | ScrollBarPart::TrackAfter);
            let mut pressed_at = along(held.horizontal, at.point);
            if on_track && (jumps || middle_drag) {
                pressed_at = self.bring_thumb(&mut held)?.unwrap_or(pressed_at);
                part = ScrollBarPart::Thumb;
            }
            held.hold = match part {
                ScrollBarPart::Thumb => {
                    held.moved |= self.stop_scroll_animation(scroller);
                    Hold::Thumb(thumb_drag::ThumbDrag {
                        middle_track: middle_drag && on_track,
                        pressed_at,
                        from: along_axis(held.horizontal, self.device_scroll_offset(scroller)?),
                        per_pixel: at.bar.scroll_per_pixel(),
                    })
                }
                _ => self.first_step(&mut held, part)?,
            };
        }
        let shown = !matches!(part, ScrollBarPart::TrackBefore | ScrollBarPart::TrackAfter)
            && at.bar.scrolls();
        self.highlight_scroll_bar(shown.then_some(ScrollBarHighlight {
            node: at.scroller,
            horizontal: at.bar.horizontal,
            part,
        }));
        self.scroll_bars.held = Some(held);
        Ok(())
    }

    /// Bring the middle of the thumb to the pointer. Returns where the middle
    /// is then.
    fn bring_thumb(&mut self, held: &mut Held) -> Result<Option<f64>, EngineError> {
        let Some((bar, (x, y))) = self.held_scroll_bar(held) else {
            return Ok(None);
        };
        let start = self.scroll_start(held)?;
        let (scroll, middle) = bar.scroll_with_thumb_at(x, y);
        self.move_held(held, start + scroll)?;
        Ok(Some(middle))
    }

    /// The offset at which the content is at the start of its bar.
    fn scroll_start(&mut self, held: &Held) -> Result<f64, EngineError> {
        let far = -f64::from(f32::MAX);
        let (x, y) = self.clamp_scroll_offset(held.scroller, far, far)?;
        Ok(f64::from(if held.horizontal { x } else { y }))
    }

    /// Scroll to an offset along the bar, on a whole pixel. The scroll goes on.
    fn move_held(&mut self, held: &mut Held, along: f64) -> Result<(), EngineError> {
        let before = self.device_scroll_offset(held.scroller)?;
        let along = along.round();
        let (x, y) = if held.horizontal {
            (along, before.1)
        } else {
            (before.0, along)
        };
        let (x, y) = self.clamp_scroll_offset(held.scroller, x, y)?;
        held.moved |= self.move_scroller(held.scroller, x, y)?;
        Ok(())
    }

    /// Scroll by one step of an arrow or of the track.
    fn first_step(&mut self, held: &mut Held, part: ScrollBarPart) -> Result<Hold, EngineError> {
        let back = matches!(part, ScrollBarPart::BackArrow | ScrollBarPart::TrackBefore);
        let arrow = matches!(part, ScrollBarPart::BackArrow | ScrollBarPart::ForwardArrow);
        let length = if arrow {
            self.device_px(ARROW_STEP)
        } else {
            (self.scrollport_length(held) * PAGE).floor().max(1.0)
        };
        let length = if back { -length } else { length };
        let now = self.device_scroll_offset(held.scroller)?;
        // A step that begins while another one runs goes on from its end.
        let running = self.running_scroll(held.scroller);
        let base = running.map_or(now, |running| running.to);
        let wanted = if held.horizontal {
            (base.0 + length, base.1)
        } else {
            (base.0, base.1 + length)
        };
        let node = self.resolve(held.scroller)?;
        let first = if self.retained_scroll_style(node).scroll_snap_axis == ScrollSnapAxis::None {
            self.clamp_scroll_offset(held.scroller, wanted.0, wanted.1)?
        } else {
            self.resolve_native_scroll_displacement(
                held.scroller,
                wanted.0 - now.0,
                wanted.1 - now.1,
            )?
        };
        let first = (f64::from(first.0), f64::from(first.1));
        let speed = running.map_or(0.0, |running| along_axis(held.horizontal, running.speed));
        held.moved = self.animate_step(held, first, speed)?;
        Ok(Hold::Step(Step {
            part,
            length,
            first,
            pressed_ms: self.animation_time(),
            seen: false,
            scrolled_ms: None,
            offset: 0.0,
            rests: false,
        }))
    }

    /// The length of the scrollport along the bar, between whole pixels.
    fn scrollport_length(&self, held: &Held) -> f64 {
        let Ok(node) = self.resolve(held.scroller) else {
            return 0.0;
        };
        self.scrollport_size(node)
            .map_or(0.0, |size| along_axis(held.horizontal, size))
    }

    /// Scroll to `to` in the time that a step of its length takes, from
    /// `speed` device pixels a millisecond. Its end is reported when the
    /// pointer lets go. Whether there is a way to go.
    fn animate_step(
        &mut self,
        held: &Held,
        to: (f64, f64),
        speed: f64,
    ) -> Result<bool, EngineError> {
        let from = self.device_scroll_offset(held.scroller)?;
        if from == to {
            return Ok(false);
        }
        if self.prefers_reduced_motion() {
            // It is there at once, and still ends when the pointer lets go.
            return self.move_scroller(held.scroller, to.0 as f32, to.1 as f32);
        }
        let way = along_axis(held.horizontal, to) - along_axis(held.horizontal, from);
        let duration = step_duration(way);
        let id = self.smooth_scroll_to_device(
            held.scroller,
            to.0,
            to.1,
            duration,
            step_easing(speed * duration, way),
        )?;
        self.hold_scroll_end(id, LOOK_MS);
        Ok(true)
    }

    /// The pointer that holds a scroll bar moved to a point, or does something
    /// else. Returns whether it still holds it: the bar can go away.
    fn follow_held_scroll_bar(&mut self, pointer: Option<(f32, f32)>) -> Result<bool, EngineError> {
        let Some(mut held) = self.scroll_bars.held.take() else {
            return Ok(false);
        };
        self.update()?;
        held.pointer = pointer.unwrap_or(held.pointer);
        let bar = self.held_scroll_bar(&held);
        let Some((bar, point)) = bar.filter(|_| !matches!(held.hold, Hold::Free)) else {
            self.highlight_scroll_bar(None);
            held.hold = Hold::Free;
            self.scroll_bars.held = Some(held);
            return Ok(false);
        };
        match &mut held.hold {
            _ if pointer.is_none() => {}
            Hold::Thumb(drag) => {
                let far = SNAPS_BACK
                    && self.document.scroll_bar_look() == ScrollBarLook::Fluent
                    && bar.distance_beside(point.0, point.1) > SNAP_BACK;
                let to = drag.offset(along(held.horizontal, point), far);
                self.move_held(&mut held, to)?;
            }
            Hold::Step(step) => step.rests = false,
            Hold::Pan { moving, .. } => *moving = true,
            Hold::Nothing | Hold::Free => {}
        }
        self.scroll_bars.held = Some(held);
        Ok(true)
    }

    /// The button lets go of the scroll bar.
    fn release_scroll_bar(&mut self) -> Result<(), EngineError> {
        let Some(held) = self.scroll_bars.held.take() else {
            return Ok(());
        };
        if !matches!(held.hold, Hold::Free) {
            self.scroll_bars.released = Some((held.pointer_id, held.element));
        }
        self.highlight_scroll_bar(None);
        let Ok(node) = self.resolve(held.scroller) else {
            return Ok(());
        };
        let snaps = self.retained_scroll_style(node).scroll_snap_axis != ScrollSnapAxis::None;
        if snaps && held.moved {
            let now = self.device_scroll_offset(held.scroller)?;
            let to = match held.hold {
                // However far a held part scrolled on, the snap position of
                // its first step has it (`snap-arrow-held`).
                Hold::Step(step) => step.first,
                _ => {
                    let end = self.resolve_native_scroll_endpoint(
                        held.scroller,
                        now.0 as f32,
                        now.1 as f32,
                    )?;
                    (f64::from(end.0), f64::from(end.1))
                }
            };
            self.animate_step(&held, to, 0.0)?;
        }
        self.end_held(&held);
        Ok(())
    }

    /// Report the end of what the press scrolled: now, or when the step that
    /// still runs is done.
    fn end_held(&mut self, held: &Held) {
        let connected = self
            .resolve(held.scroller)
            .is_ok_and(|node| self.node_is_connected(node));
        if connected && !self.release_scroll_end(held.scroller) && held.moved {
            self.end_scroll(held.scroller);
        }
    }

    /// Hover what is under a pointer whose main button let go of a scroll bar.
    /// Outside the page that is nothing.
    pub fn pointer_left_scroll_bar(
        &mut self,
        pointer_id: u64,
        x: f32,
        y: f32,
    ) -> Result<PointerUpdate, EngineError> {
        self.route_pointer(pointer_id, x, y, false, false)
    }

    /// The pointer lets go of its scroll bar without a release.
    pub(crate) fn forget_scroll_bar(&mut self, pointer_id: u64) {
        let held = self.scroll_bars.held;
        if let Some(held) = held.filter(|held| held.pointer_id == pointer_id) {
            self.scroll_bars.held = None;
            self.highlight_scroll_bar(None);
            self.end_held(&held);
        }
    }

    /// Whether a held part or a middle-button pan needs the next frame.
    pub(crate) fn scroll_bar_repeats(&self) -> bool {
        matches!(
            self.scroll_bars.held,
            Some(Held {
                hold: Hold::Step(Step { rests: false, .. }) | Hold::Pan { moving: true, .. },
                ..
            })
        )
    }

    /// A held arrow's or track's part of a frame.
    pub(crate) fn sample_scroll_bar(&mut self) -> Result<(), EngineError> {
        let Some(mut held) = self.scroll_bars.held else {
            return Ok(());
        };
        let Hold::Step(mut step) = held.hold else {
            return self.sample_middle_pan(held);
        };
        if step.rests {
            return Ok(());
        }
        let now = self.animation_time();
        if !std::mem::replace(&mut step.seen, true) {
            step.pressed_ms = step.pressed_ms.max(now - LOOK_MS);
        }
        if now - step.pressed_ms >= REPEAT_DELAY_MS && self.running_scroll(held.scroller).is_none()
        {
            // The first of these frames is a whole one (`times`).
            let mut left = now - step.scrolled_ms.unwrap_or(now - LOOK_MS);
            while left > 0.01 && !step.rests {
                let time = left.min(LOOK_MS);
                left -= time;
                self.scroll_on(&mut held, &mut step, time)?;
            }
            step.scrolled_ms = (!step.rests).then_some(now);
        }
        held.hold = Hold::Step(step);
        self.scroll_bars.held = Some(held);
        Ok(())
    }

    /// Scroll on for a time of at most a frame, while the pointer is on the
    /// pressed part.
    fn scroll_on(
        &mut self,
        held: &mut Held,
        step: &mut Step,
        time_ms: f64,
    ) -> Result<(), EngineError> {
        self.update()?;
        let on = self
            .held_scroll_bar(held)
            .and_then(|(bar, (x, y))| bar.part_at(x, y));
        if on != Some(step.part) {
            step.rests = true;
            return Ok(());
        }
        let from = along_axis(held.horizontal, self.device_scroll_offset(held.scroller)?);
        // Another scroll can have happened since.
        if step.scrolled_ms.is_none() || step.offset.round() != from {
            step.offset = from;
        }
        step.offset += step.length * REPEATS_PER_SECOND / 1000.0 * time_ms;
        self.move_held(held, step.offset)?;
        let to = along_axis(held.horizontal, self.device_scroll_offset(held.scroller)?);
        // At the end of the content.
        step.rests = to != step.offset.round();
        step.scrolled_ms = Some(self.animation_time());
        Ok(())
    }
}

fn along(horizontal: bool, (x, y): (f32, f32)) -> f64 {
    f64::from(if horizontal { x } else { y })
}

fn along_axis(horizontal: bool, (x, y): (f64, f64)) -> f64 {
    if horizontal {
        x
    } else {
        y
    }
}

/// How long a step over `way` device pixels takes, in milliseconds: a longer
/// one is quicker (`times`, `steps`).
fn step_duration(way: f64) -> f64 {
    let long = (way.abs() - SHORT_STEP) / (LONG_STEP - SHORT_STEP);
    STEP_MS.0 + (STEP_MS.1 - STEP_MS.0) * long.clamp(0.0, 1.0)
}

/// The curve of a step over `way`: slow at both ends, or from the pace that a
/// step before it still has. `distance` is how far that pace would go in the
/// time of the step.
fn step_easing(distance: f64, way: f64) -> Easing {
    let slope = if way == 0.0 { 0.0 } else { distance / way };
    Easing::CubicBezier {
        x1: 0.42,
        y1: 0.42 * slope,
        x2: 0.58,
        y2: 1.0,
    }
}
