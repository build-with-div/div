//! Scrolls that take time and scrolls by a finger.
//!
//! What `scroll-behavior`, `touch-action` and `overscroll-behavior` do, how a
//! finger's movement becomes a scroll and how a fling runs out are measured in
//! pinned Chromium 147: `tests/fidelity/fixtures/touch-and-caret-v1`. The
//! numbers in this file are read off those captures:
//!
//! - a scripted smooth scroll takes 1/60 s times the square root of its longer
//!   side in device pixels, on `cubic-bezier(0.4, 0, 0, 1)`;
//! - a fling at `v` CSS pixels a second takes `v / 2300` seconds, at most two,
//!   and goes 1000 pixels times the square of the uncapped time, at most
//!   three layout viewports. It starts at the finger's speed.

use crate::{Engine, EngineError, NodeHandle, ScrollAnimationId};
use div_dom::{ElementTag, FormControlRole, NodeId};
use div_style::{Display, Easing, OverscrollBehavior, ScrollBehavior, TouchAction};

/// How a script's scroll gets to its place, as the DOM's `behavior`.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub enum ScrollToBehavior {
    /// As the scroller's `scroll-behavior` says.
    #[default]
    Auto,
    /// At once.
    Instant,
    /// Animated.
    Smooth,
}

/// The deceleration a fling's duration comes from, in CSS pixels per second
/// squared (`curves.json`, `flung`: the uncapped swipes through 2600 px/s).
const FLING_DECELERATION: f64 = 2300.0;
/// The longest fling time, in seconds (`curves.json`, fast `flung` traces).
const FLING_LONGEST: f64 = 2.0;
/// How far a fling of one second goes, in CSS pixels (`flung`, 2300 px/s).
const FLING_REACH: f64 = 1000.0;
/// The cap is relative to the layout viewport, not the target scrollport
/// (`curves.json`, `fling_limits`: e.g. the two 457 px / 6000 px/s cases).
const FLING_VIEWPORTS: f64 = 3.0;

/// A scroll that goes on after the finger left.
#[derive(Debug, Clone)]
struct Fling {
    scroller: NodeHandle,
    /// The time of its first frame.
    started_ms: Option<f64>,
    duration_ms: f64,
    /// In device pixels.
    distance: (f64, f64),
    /// The unrounded pan offset relative to the exposed offset at release.
    fraction: (f64, f64),
    applied: (f64, f64),
    easing: Easing,
    /// Whether the pan before it or the fling itself moved anything.
    moved: bool,
}

/// The scroller a finger drags. Its offset is kept with its fraction; the
/// document gets whole device pixels.
#[derive(Debug, Clone, Copy)]
struct Panned {
    scroller: NodeHandle,
    offset: (f64, f64),
    published: (f64, f64),
    /// Whether the finger moved it, so that its scroll has an end.
    moved: bool,
}

#[derive(Debug, Default)]
pub(crate) struct ScrollMotion {
    fling: Option<Fling>,
    panned: Option<Panned>,
    /// Counts what can move content under a resting pointer without a
    /// layout: scrolling and clipping.
    pub(crate) moved: u64,
    /// The count and the layout generations the hover state was last
    /// brought up to date with.
    hovered: Option<(u64, u64)>,
}

impl Engine {
    /// The content of `handle` moved by `dy` device pixels under the finger
    /// that drags it.
    pub(crate) fn shift_pan(&mut self, handle: NodeHandle, dy: f64) {
        if let Some(panned) = &mut self.scroll_motion.panned {
            if panned.scroller == handle {
                panned.offset.1 += dy;
                panned.published.1 += dy;
            }
        }
    }

    /// Whether a scroll of `handle` is animated.
    fn scrolls_smoothly(
        &self,
        handle: NodeHandle,
        behavior: ScrollToBehavior,
    ) -> Result<bool, EngineError> {
        let mut node = self.resolve(handle)?;
        if node == self.document.root() {
            // The viewport takes it from the document element, not the body.
            node = self.document.document_element().unwrap_or(node);
        }
        Ok(match behavior {
            ScrollToBehavior::Instant => false,
            ScrollToBehavior::Smooth => true,
            ScrollToBehavior::Auto => {
                self.document.node(node).style.scroll_behavior == ScrollBehavior::Smooth
            }
        })
    }

    /// Scroll to an offset in CSS pixels, at once or animated.
    pub fn scroll_to_with(
        &mut self,
        handle: NodeHandle,
        x: f64,
        y: f64,
        behavior: ScrollToBehavior,
    ) -> Result<(), EngineError> {
        if !self.scrolls_smoothly(handle, behavior)? {
            return self.scroll_to(handle, x, y);
        }
        if !x.is_finite() || !y.is_finite() {
            return Err(EngineError::InvalidInput("scroll offsets must be finite"));
        }
        let zoom = self.document.element_zoom(self.resolve(handle)?);
        let (x, y) = (self.device_px(x * zoom), self.device_px(y * zoom));
        self.smooth_scroll_by_script(handle, x, y)
    }

    /// Scroll by a distance in CSS pixels, at once or animated.
    pub fn scroll_by_with(
        &mut self,
        handle: NodeHandle,
        dx: f64,
        dy: f64,
        behavior: ScrollToBehavior,
    ) -> Result<(), EngineError> {
        if !self.scrolls_smoothly(handle, behavior)? {
            return self.scroll_by(handle, dx, dy);
        }
        if !dx.is_finite() || !dy.is_finite() {
            return Err(EngineError::InvalidInput("scroll deltas must be finite"));
        }
        self.update()?;
        let (dx, dy) = (self.device_px(dx), self.device_px(dy));
        let (x, y) = self.resolve_native_scroll_displacement(handle, dx, dy)?;
        self.smooth_scroll_by_script(handle, f64::from(x), f64::from(y))
    }

    /// Move a scroller that a reveal chose, as its `scroll-behavior` says.
    pub(crate) fn scroll_for_reveal(
        &mut self,
        handle: NodeHandle,
        x: f64,
        y: f64,
        behavior: ScrollToBehavior,
    ) -> Result<(), EngineError> {
        if self.scrolls_smoothly(handle, behavior)? {
            self.smooth_scroll_by_script(handle, x, y)
        } else {
            self.scroll_to_resolved(handle, x as f32, y as f32)
        }
    }

    fn smooth_scroll_by_script(
        &mut self,
        handle: NodeHandle,
        x: f64,
        y: f64,
    ) -> Result<(), EngineError> {
        let to = self.clamp_scroll_offset(handle, x, y)?;
        let to = self.resolve_native_scroll_endpoint(handle, to.0, to.1)?;
        let from = self.device_scroll_offset(handle)?;
        let longer = (f64::from(to.0) - from.0)
            .abs()
            .max((f64::from(to.1) - from.1).abs());
        if longer == 0.0 {
            return self.scroll_to_resolved(handle, to.0, to.1);
        }
        let easing = Easing::CubicBezier {
            x1: 0.4,
            y1: 0.0,
            x2: 0.0,
            y2: 1.0,
        };
        let duration_ms = longer.sqrt() * 1000.0 / 60.0;
        let id: ScrollAnimationId = self.smooth_scroll_to_device(
            handle,
            f64::from(to.0),
            f64::from(to.1),
            duration_ms,
            easing,
        )?;
        self.start_scroll_at_next_frame(id);
        Ok(())
    }

    /// An inline box that `touch-action` applies to: a picture, a canvas or a
    /// control.
    fn is_replaced_inline(&self, node: NodeId) -> bool {
        let data = self.document.node(node);
        data.form_control.is_some()
            || matches!(
                data.tag,
                ElementTag::Image | ElementTag::Canvas | ElementTag::Svg | ElementTag::Video
            )
    }

    /// The directions a pan from `target` may take: left, right, up and down
    /// for the finger's own movement, as every `touch-action` from the target
    /// to the scroller around it allows. `overflow: hidden` is no such
    /// scroller, and the viewport ends the chain at the document element.
    fn pan_directions(&self, target: NodeHandle) -> Result<TouchAction, EngineError> {
        let mut allowed = TouchAction::default();
        let mut current = Some(self.resolve(target)?);
        while let Some(node) = current {
            let data = self.document.node(node);
            let style = &data.style;
            let applies = !matches!(
                style.display,
                Display::Contents
                    | Display::TableRow
                    | Display::TableRowGroup
                    | Display::TableHeaderGroup
                    | Display::TableFooterGroup
                    | Display::TableColumn
                    | Display::TableColumnGroup
            ) && (style.display != Display::Inline || self.is_replaced_inline(node));
            if applies {
                let own = style.touch_action;
                allowed.pan_x.0 &= own.pan_x.0;
                allowed.pan_x.1 &= own.pan_x.1;
                allowed.pan_y.0 &= own.pan_y.0;
                allowed.pan_y.1 &= own.pan_y.1;
            }
            if data.form_control == Some(FormControlRole::Range) {
                // The slider takes the movement along it for itself.
                if style.writing_mode.is_horizontal() {
                    allowed.pan_x = (false, false);
                } else {
                    allowed.pan_y = (false, false);
                }
            }
            let root = node == self.document.root()
                || Some(node) == self.document.document_element()
                || self.document.body_element() == Some(node);
            if !root && (style.overflow_x.is_scrollable() || style.overflow_y.is_scrollable()) {
                break;
            }
            current = (!data.parent.is_none()).then_some(data.parent);
        }
        Ok(allowed)
    }

    /// Whether a finger that moved by (`dx`, `dy`) from `target` pans, and
    /// along which axes. The movement's longer axis decides; the shorter one
    /// joins in when it is allowed too.
    pub fn pan_axes(
        &mut self,
        target: NodeHandle,
        dx: f64,
        dy: f64,
    ) -> Result<Option<(bool, bool)>, EngineError> {
        self.update()?;
        let allowed = self.pan_directions(target)?;
        // `pan-left` is for content that scrolls left, so a finger that
        // moves right.
        let along = |(back, forward): (bool, bool), moved: f64| {
            if moved > 0.0 {
                back
            } else if moved < 0.0 {
                forward
            } else {
                back || forward
            }
        };
        let axes = (along(allowed.pan_x, dx), along(allowed.pan_y, dy));
        let pans = if dx.abs() > dy.abs() { axes.0 } else { axes.1 };
        Ok(pans.then_some(axes))
    }

    /// Take hold of the scroller that a pan from `target` by (`dx`, `dy`) CSS
    /// pixels moves: the first one outwards with room that way. The pan stays
    /// with it to its end. `overscroll-behavior` ends the search.
    pub fn begin_pan(&mut self, target: NodeHandle, dx: f64, dy: f64) -> Result<(), EngineError> {
        self.update()?;
        if let Some(before) = self.scroll_motion.panned.take() {
            self.end_moved_scroll(before.scroller, before.moved);
        }
        let target_node = self.resolve(target)?;
        let (mut dx, mut dy) = (dx, dy);
        let mut current = Some(target);
        while let Some(handle) = current {
            let node = self.resolve(handle)?;
            let in_scroll_box = self.scrolls_with(node, target_node);
            if in_scroll_box && self.has_room(handle, node, (dx, dy))? {
                let offset = self.device_scroll_offset(handle)?;
                let moved = self.stop_scroll_animation(handle);
                self.scroll_motion.panned = Some(Panned {
                    scroller: handle,
                    offset,
                    published: offset,
                    moved,
                });
                return Ok(());
            }
            if in_scroll_box {
                self.keep_overscroll(node, &mut dx, &mut dy);
                if dx == 0.0 && dy == 0.0 {
                    return Ok(());
                }
            }
            current = self.parent(handle)?;
        }
        Ok(())
    }

    /// Drop the parts of a scroll that `overscroll-behavior` keeps from the
    /// scrollers around `node`.
    pub(crate) fn keep_overscroll(&self, node: NodeId, dx: &mut f64, dy: &mut f64) {
        let style = &self.document.node(node).style;
        if !style.is_scroll_container() {
            return;
        }
        if style.overscroll_behavior_x != OverscrollBehavior::Auto {
            *dx = 0.0;
        }
        if style.overscroll_behavior_y != OverscrollBehavior::Auto {
            *dy = 0.0;
        }
    }

    /// Whether the user can scroll `handle` by any part of (`dx`, `dy`).
    fn has_room(
        &mut self,
        handle: NodeHandle,
        node: NodeId,
        (dx, dy): (f64, f64),
    ) -> Result<bool, EngineError> {
        let Some(area) = self.layout_scroll_area(node) else {
            return Ok(false);
        };
        let before = self.device_scroll_offset(handle)?;
        let step = |delta: f64, scrolls: bool| if scrolls { delta.signum() } else { 0.0 };
        let dx = if dx == 0.0 {
            0.0
        } else {
            step(dx, area.overflow_x.is_scrollable())
        };
        let dy = if dy == 0.0 {
            0.0
        } else {
            step(dy, area.overflow_y.is_scrollable())
        };
        let after = self.clamp_scroll_offset(handle, before.0 + dx, before.1 + dy)?;
        Ok((f64::from(after.0), f64::from(after.1)) != before)
    }

    /// Scroll what [`Self::begin_pan`] took hold of by (`dx`, `dy`) CSS
    /// pixels. What it has no room for is lost.
    pub fn pan_by(&mut self, dx: f64, dy: f64) -> Result<(), EngineError> {
        let Some(mut panned) = self.scroll_motion.panned else {
            return Ok(());
        };
        let Ok(node) = self.resolve(panned.scroller) else {
            self.scroll_motion.panned = None;
            return Ok(());
        };
        self.update()?;
        let Some(area) = self.layout_scroll_area(node) else {
            return Ok(());
        };
        let now = self.device_scroll_offset(panned.scroller)?;
        if now != panned.published {
            // Something else scrolled it meanwhile: go on from there.
            panned.offset = now;
        }
        if area.overflow_x.is_scrollable() {
            panned.offset.0 += self.device_px(dx);
        }
        if area.overflow_y.is_scrollable() {
            panned.offset.1 += self.device_px(dy);
        }
        // Clamping rounds, so ask for the limits and keep the fraction.
        let least = self.clamp_scroll_offset(panned.scroller, -1e9, -1e9)?;
        let most = self.clamp_scroll_offset(panned.scroller, 1e9, 1e9)?;
        panned.offset.0 = panned.offset.0.clamp(least.0.into(), most.0.into());
        panned.offset.1 = panned.offset.1.clamp(least.1.into(), most.1.into());
        panned.moved |= self.move_scroller(
            panned.scroller,
            panned.offset.0.round() as f32,
            panned.offset.1.round() as f32,
        )?;
        panned.published = self.device_scroll_offset(panned.scroller)?;
        self.scroll_motion.panned = Some(panned);
        Ok(())
    }

    /// The finger left while the content moved at (`vx`, `vy`) CSS pixels a
    /// second: let it run out, and end on a snap position if the scroller has
    /// them.
    pub fn end_pan(&mut self, vx: f64, vy: f64) -> Result<(), EngineError> {
        let Some(panned) = self.scroll_motion.panned.take() else {
            return Ok(());
        };
        let scroller = panned.scroller;
        let Ok(node) = self.resolve(scroller) else {
            return Ok(());
        };
        self.update()?;
        let Some(area) = self.layout_scroll_area(node) else {
            self.end_moved_scroll(scroller, panned.moved);
            return Ok(());
        };
        let speed = vx.abs().max(vy.abs());
        let natural_seconds = speed / FLING_DECELERATION;
        let seconds = natural_seconds.min(FLING_LONGEST);
        let reach = FLING_REACH * natural_seconds * natural_seconds;
        let (width, height) = self.viewport().logical_size();
        let distance = |velocity: f64, viewport: f64, scrolls: bool| {
            if !scrolls || speed == 0.0 {
                return 0.0;
            }
            let distance = (velocity / speed * reach)
                .clamp(-viewport * FLING_VIEWPORTS, viewport * FLING_VIEWPORTS);
            self.device_px(distance)
        };
        let mut distance = (
            distance(vx, width, area.overflow_x.is_scrollable()),
            distance(vy, height, area.overflow_y.is_scrollable()),
        );
        let from = self.device_scroll_offset(scroller)?;
        let mut fraction = if panned.published == from {
            (panned.offset.0 - from.0, panned.offset.1 - from.1)
        } else {
            (0.0, 0.0)
        };
        let end = self.clamp_scroll_offset(scroller, from.0 + distance.0, from.1 + distance.1)?;
        let snapped = self.resolve_native_scroll_endpoint(scroller, end.0, end.1)?;
        if snapped != end {
            fraction = (0.0, 0.0);
            distance = (f64::from(snapped.0) - from.0, f64::from(snapped.1) - from.1);
            if speed == 0.0 {
                return self.smooth_scroll_by_script(
                    scroller,
                    f64::from(snapped.0),
                    f64::from(snapped.1),
                );
            }
        }
        let longer = distance.0.abs().max(distance.1.abs());
        if longer < 0.5 {
            self.end_moved_scroll(scroller, panned.moved);
            return Ok(());
        }
        // Approximate the flung frame traces in `curves.json`. The curve
        // leaves at the finger's speed if its first handle fits the unit
        // square and levels off at the endpoint. Endpoint parity does not
        // imply that the intermediate samples match.
        let slope = self.device_px(speed) * seconds / longer;
        self.scroll_motion.fling = Some(Fling {
            scroller,
            started_ms: None,
            duration_ms: seconds * 1000.0,
            distance,
            fraction,
            applied: (0.0, 0.0),
            moved: panned.moved,
            easing: Easing::CubicBezier {
                x1: 0.2,
                y1: (0.2 * slope).min(1.0),
                x2: 0.55,
                y2: 1.0,
            },
        });
        Ok(())
    }

    /// Report the end of a scroll by hand, if it moved anything.
    fn end_moved_scroll(&mut self, scroller: NodeHandle, moved: bool) {
        if moved {
            self.end_scroll(scroller);
        }
    }

    /// Stop a running fling. Whether there was one.
    pub fn stop_fling(&mut self) -> bool {
        let Some(fling) = self.scroll_motion.fling.take() else {
            return false;
        };
        self.end_moved_scroll(fling.scroller, fling.moved);
        true
    }

    pub(crate) fn is_flinging(&self) -> bool {
        self.scroll_motion.fling.is_some()
    }

    /// The fling's part of a frame. It adds to the offset, so a script can
    /// scroll meanwhile.
    pub(crate) fn sample_fling(&mut self) -> Result<(), EngineError> {
        let Some(mut fling) = self.scroll_motion.fling.take() else {
            return Ok(());
        };
        if self.resolve(fling.scroller).is_err() {
            return Ok(());
        }
        let now = self.animation_time();
        let started = *fling.started_ms.get_or_insert(now);
        let progress = ((now - started) / fling.duration_ms).clamp(0.0, 1.0);
        let along = fling.easing.sample(progress);
        // Publish whole device pixels reached along the curve, including the
        // pan's last fraction. Do not round each delta or publish a pixel
        // the fling has not reached yet. The initial pan may have rounded up.
        let reached = |distance: f64, fraction: f64| {
            let traveled = distance * along;
            if distance > 0.0 {
                (traveled + fraction).floor().max(0.0)
            } else if distance < 0.0 {
                (traveled + fraction).ceil().min(0.0)
            } else {
                0.0
            }
        };
        let target = (
            reached(fling.distance.0, fling.fraction.0),
            reached(fling.distance.1, fling.fraction.1),
        );
        let whole = (target.0 - fling.applied.0, target.1 - fling.applied.1);
        let before = self.device_scroll_offset(fling.scroller)?;
        if whole != (0.0, 0.0) {
            let (x, y) =
                self.clamp_scroll_offset(fling.scroller, before.0 + whole.0, before.1 + whole.1)?;
            fling.moved |= self.move_scroller(fling.scroller, x, y)?;
            fling.applied = target;
            if self.device_scroll_offset(fling.scroller)? == before {
                // At the limit.
                self.end_moved_scroll(fling.scroller, fling.moved);
                return Ok(());
            }
        }
        if progress < 1.0 {
            self.scroll_motion.fling = Some(fling);
        } else {
            self.end_moved_scroll(fling.scroller, fling.moved);
        }
        Ok(())
    }

    /// Whether content may have moved under a resting pointer since the last
    /// call: after a layout, a scroll, or a change of a transform, a clip or
    /// the paint order. `pointer-events`, `visibility` and `inert` alone are
    /// no reason; pinned Chromium 147 waits for the next movement then.
    pub fn take_content_moved(&mut self) -> bool {
        let generations = self.dirty_generations;
        let now = (
            self.scroll_motion.moved,
            generations.layout + generations.intrinsic + generations.tree + generations.compositing,
        );
        self.scroll_motion.hovered.replace(now) != Some(now)
    }

    /// Whether a scripted animation moves `handle`. The wheel has no lasting
    /// effect on it meanwhile.
    pub(crate) fn scrolls_by_script(&self, handle: NodeHandle) -> bool {
        self.scroll_animations
            .values()
            .any(|animation| animation.target == handle && animation.by_script)
    }
}
