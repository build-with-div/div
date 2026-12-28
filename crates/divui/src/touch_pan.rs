//! A finger scrolls: when a touch becomes a pan, what the page hears of it,
//! and how fast it goes on when the finger leaves.
//!
//! Every number and rule is measured in pinned Chromium 147, on Linux with
//! CDP touch input (`tests/fidelity/fixtures/touch-and-caret-v1`: `touch`,
//! `rails` and `flings`):
//!
//! - A finger that is more than 15 CSS pixels from where it went down pans, if
//!   `touch-action` lets it. The page gets that `pointermove`, then
//!   `pointercancel` and the events of its end, and no more of the finger.
//!   Those 15 pixels are lost. Cancelled `pointerdown` and `pointermove`
//!   events change nothing.
//! - A pan that `touch-action` refuses at its start stays refused: the page
//!   gets all of the finger.
//! - A nearly straight pan keeps to its axis until the finger has gone 47
//!   pixels to the side before it went as far ahead.
//! - The scroller found at the start keeps the pan to its end.
//! - Several fingers pan by their middle. When one leaves, the pan is over.
//! - The speed at the end is that of a parabola through the last 100 ms of
//!   movement. A finger that rested for at least 80 ms, or that turned back,
//!   lets go without speed.
//! - A finger on a fling stops it, and is no tap.

use super::*;
use crate::pointer::{PointerId, PointerInput, PointerInputKind, PointerType};
use std::collections::VecDeque;

/// How far a finger may move and still tap, in CSS pixels (`touch`, `slop_vertical`).
pub(super) const TAP_SLOP: f64 = 15.0;
/// At this sideways displacement the pan starts free (`touch_calibration`, `rail_side_30`).
const STRAIGHT_SIDE: f64 = 30.0;
/// The pan rails only above this ratio (`touch_calibration`, `rail_ratio_25` and `_25.01`).
const STRAIGHT_RATIO: f64 = 1.25;
/// The rail breaks above this displacement (`touch_calibration`, `rail_release_46.875` and `_46.876`).
const RAIL_WIDTH: f64 = 46.875;
/// The speed history in ms (`touch_calibration`, `speed_sample_age_100` and `_101`).
const SPEED_WINDOW: f64 = 100.0;
/// The first rest duration in ms that stops a fling (`touch_calibration`, `fling_hold_79` and `_80`).
const LONGEST_REST: f64 = 80.0;

#[derive(Debug, Clone, Copy)]
struct Finger {
    id: PointerId,
    down: (f64, f64),
    at: (f64, f64),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Phase {
    /// The fingers have not moved far enough.
    Waiting,
    /// `touch-action` keeps the fingers for the page.
    Refused,
    Panning,
    /// A finger of several left. The others do nothing more.
    Over,
}

/// The fingers on the page.
#[derive(Debug, Clone)]
pub(super) struct Pan {
    target: NodeHandle,
    fingers: Vec<Finger>,
    phase: Phase,
    /// The fingers' middle at the last scroll.
    at: (f64, f64),
    /// The axes `touch-action` lets the pan move along.
    axes: (bool, bool),
    /// The axis a straight pan keeps to: 0 for x, 1 for y.
    rail: Option<usize>,
    /// The way since the rail was last found straight, along x and y.
    since: [f64; 2],
    /// The fingers' middle over time, in milliseconds.
    trail: VecDeque<(f64, (f64, f64))>,
}

impl Pan {
    fn middle(&self, point: impl Fn(&Finger) -> (f64, f64)) -> (f64, f64) {
        let count = self.fingers.len().max(1) as f64;
        let sum = self
            .fingers
            .iter()
            .map(point)
            .fold((0.0, 0.0), |sum, at| (sum.0 + at.0, sum.1 + at.1));
        (sum.0 / count, sum.1 / count)
    }

    fn record(&mut self, now: f64) {
        self.trail.push_back((now, self.middle(|finger| finger.at)));
        while self
            .trail
            .front()
            .is_some_and(|(time, _)| now - time > SPEED_WINDOW)
        {
            self.trail.pop_front();
        }
    }

    /// Start or keep to a rail for a movement, and take out what it holds
    /// back.
    fn on_rail(&mut self, moved: (f64, f64)) -> (f64, f64) {
        let moved = if let Some(ahead) = self.rail {
            self.since[0] += moved.0.abs();
            self.since[1] += moved.1.abs();
            if self.since[1 - ahead] > RAIL_WIDTH {
                self.rail = None;
                moved
            } else {
                if self.since[ahead] > RAIL_WIDTH {
                    self.since = [0.0; 2];
                }
                if ahead == 0 {
                    (moved.0, 0.0)
                } else {
                    (0.0, moved.1)
                }
            }
        } else {
            moved
        };
        (
            if self.axes.0 { moved.0 } else { 0.0 },
            if self.axes.1 { moved.1 } else { 0.0 },
        )
    }

    /// The speed the fingers left with, in CSS pixels a second.
    fn speed(&self, now: f64) -> (f64, f64) {
        let Some(&(last, _)) = self.trail.back() else {
            return (0.0, 0.0);
        };
        if now - last >= LONGEST_REST {
            return (0.0, 0.0);
        }
        let along = |axis: usize| {
            if self.rail.is_some_and(|rail| rail != axis) || !self.axis(axis) {
                return 0.0;
            }
            let points: Vec<_> = self
                .trail
                .iter()
                .map(|&(time, at)| ((time - last) / 1000.0, if axis == 0 { at.0 } else { at.1 }))
                .collect();
            let speed = last_slope(&points);
            let way = points[points.len() - 1].1 - points[0].1;
            if speed * way > 0.0 {
                speed
            } else {
                0.0
            }
        };
        (along(0), along(1))
    }

    fn axis(&self, axis: usize) -> bool {
        if axis == 0 {
            self.axes.0
        } else {
            self.axes.1
        }
    }
}

/// The slope at time 0 of the parabola that fits the `(time, place)` points
/// best, or of the line when there are only two.
fn last_slope(points: &[(f64, f64)]) -> f64 {
    let sum = |term: &dyn Fn(f64, f64) -> f64| -> f64 {
        points.iter().map(|&(time, place)| term(time, place)).sum()
    };
    let count = points.len() as f64;
    let (t1, t2, t3, t4) = (
        sum(&|t, _| t),
        sum(&|t, _| t * t),
        sum(&|t, _| t * t * t),
        sum(&|t, _| t * t * t * t),
    );
    let (p0, p1, p2) = (sum(&|_, p| p), sum(&|t, p| t * p), sum(&|t, p| t * t * p));
    if points.len() > 2 {
        // Cramer's rule on the normal equations.
        let determinant =
            count * (t2 * t4 - t3 * t3) - t1 * (t1 * t4 - t3 * t2) + t2 * (t1 * t3 - t2 * t2);
        if determinant.abs() > 1e-18 {
            let slope =
                count * (p1 * t4 - t3 * p2) - p0 * (t1 * t4 - t3 * t2) + t2 * (t1 * p2 - p1 * t2);
            return slope / determinant;
        }
    }
    let determinant = count * t2 - t1 * t1;
    if determinant.abs() > 1e-12 {
        (count * p1 - t1 * p0) / determinant
    } else {
        0.0
    }
}

impl Document {
    fn with_pan<T>(&self, use_pan: impl FnOnce(&mut Option<Pan>) -> T) -> Result<T, Error> {
        let mut state = self
            .inner
            .pointers
            .try_borrow_mut()
            .map_err(|_| Error::ReentrantMutation)?;
        Ok(use_pan(&mut state.pan))
    }

    /// Follow a touch before the page gets it. Whether a pan keeps it from
    /// the page. A touch that stopped a fling is `spent`: it doesn't tap.
    pub(super) fn follow_touch(
        &self,
        input: &PointerInput,
        spent: &mut bool,
    ) -> Result<bool, Error> {
        let at = (f64::from(input.x), f64::from(input.y));
        let now = self.input_time(input)?;
        match input.kind {
            PointerInputKind::Down => {
                let finger = Finger {
                    id: input.pointer_id,
                    down: at,
                    at,
                };
                let first = self.with_pan(|pan| pan.is_none())?;
                if first {
                    let target = self.with_engine_mut(|engine| {
                        *spent = engine.stop_fling();
                        Ok(engine
                            .hit_test(input.x, input.y)?
                            .unwrap_or_else(|| engine.root()))
                    })?;
                    self.with_pan(|pan| {
                        *pan = Some(Pan {
                            target,
                            fingers: vec![finger],
                            phase: Phase::Waiting,
                            at,
                            axes: (true, true),
                            rail: None,
                            since: [0.0; 2],
                            trail: VecDeque::from([(now, at)]),
                        });
                    })?;
                    return Ok(false);
                }
                self.with_pan(|pan| {
                    pan.as_mut().is_some_and(|pan| {
                        pan.fingers.retain(|other| other.id != finger.id);
                        pan.fingers.push(finger);
                        pan.at = pan.middle(|finger| finger.at);
                        pan.trail.clear();
                        pan.record(now);
                        matches!(pan.phase, Phase::Panning | Phase::Over)
                    })
                })
            }
            PointerInputKind::Move => {
                let moved = self.with_pan(|pan| {
                    let pan = pan.as_mut()?;
                    let finger = pan.fingers.iter_mut().find(|f| f.id == input.pointer_id)?;
                    finger.at = at;
                    pan.record(now);
                    match pan.phase {
                        Phase::Waiting | Phase::Refused => None,
                        Phase::Over => Some((0.0, 0.0)),
                        Phase::Panning => {
                            let middle = pan.middle(|finger| finger.at);
                            let before = std::mem::replace(&mut pan.at, middle);
                            Some(pan.on_rail((middle.0 - before.0, middle.1 - before.1)))
                        }
                    }
                })?;
                let Some(moved) = moved else {
                    return Ok(false);
                };
                self.with_engine_mut(|engine| engine.pan_by(-moved.0, -moved.1))?;
                Ok(true)
            }
            PointerInputKind::Up
            | PointerInputKind::Cancel
            | PointerInputKind::Leave
            | PointerInputKind::ReleaseMissed => {
                let ended = self.with_pan(|slot| {
                    let pan = slot.as_mut()?;
                    let speed = if input.kind == PointerInputKind::Up && pan.fingers.len() == 1 {
                        pan.speed(now)
                    } else {
                        (0.0, 0.0)
                    };
                    pan.fingers.retain(|finger| finger.id != input.pointer_id);
                    let phase = pan.phase;
                    if pan.fingers.is_empty() {
                        *slot = None;
                    } else if phase == Phase::Panning {
                        pan.phase = Phase::Over;
                    }
                    Some((phase, speed))
                })?;
                match ended {
                    Some((Phase::Panning, speed)) => {
                        self.with_engine_mut(|engine| engine.end_pan(-speed.0, -speed.1))?;
                        Ok(true)
                    }
                    Some((Phase::Over, _)) => Ok(true),
                    _ => Ok(false),
                }
            }
        }
    }

    /// After the page got a touch's movement: start the pan if the finger is
    /// far enough.
    pub(super) fn begin_touch_pan(&self) -> Result<(), Error> {
        let started = self.with_pan(|pan| {
            let pan = pan.as_ref().filter(|pan| pan.phase == Phase::Waiting)?;
            let far = pan
                .fingers
                .iter()
                .map(|finger| (finger.at.0 - finger.down.0).hypot(finger.at.1 - finger.down.1))
                .fold(0.0, f64::max);
            let (down, at) = (
                pan.middle(|finger| finger.down),
                pan.middle(|finger| finger.at),
            );
            (far > TAP_SLOP).then_some((pan.target, far, (at.0 - down.0, at.1 - down.1), at))
        })?;
        let Some((target, far, moved, at)) = started else {
            return Ok(());
        };
        let axes = if self.target_is_live(target)? {
            self.with_engine_mut(|engine| engine.pan_axes(target, moved.0, moved.1))?
        } else {
            None
        };
        let Some(axes) = axes else {
            self.with_pan(|pan| {
                if let Some(pan) = pan {
                    pan.phase = Phase::Refused;
                }
            })?;
            return Ok(());
        };
        let (side, ahead) = (
            moved.0.abs().min(moved.1.abs()),
            moved.0.abs().max(moved.1.abs()),
        );
        let part = (far - TAP_SLOP) / far;
        let begun = self.with_pan(|pan| {
            let pan = pan.as_mut()?;
            pan.phase = Phase::Panning;
            pan.axes = axes;
            pan.at = at;
            if side < STRAIGHT_SIDE && ahead > STRAIGHT_RATIO * side {
                pan.rail = Some(usize::from(moved.1.abs() > moved.0.abs()));
            }
            let first = pan.on_rail((moved.0 * part, moved.1 * part));
            Some((first, pan.fingers.clone()))
        })?;
        let Some((first, fingers)) = begun else {
            return Ok(());
        };
        self.with_engine_mut(|engine| {
            engine.begin_pan(target, -first.0, -first.1)?;
            engine.pan_by(-first.0, -first.1)
        })?;
        for finger in fingers {
            self.cancel_for_pan(finger.id, (finger.at.0 as f32, finger.at.1 as f32))?;
        }
        Ok(())
    }

    /// The time of `input` in milliseconds: its own, or now.
    fn input_time(&self, input: &PointerInput) -> Result<f64, Error> {
        if let Some(time) = input.time_ms {
            return Ok(time);
        }
        let state = self
            .inner
            .pointers
            .try_borrow()
            .map_err(|_| Error::ReentrantMutation)?;
        Ok(state.epoch.elapsed().as_secs_f64() * 1000.0)
    }

    fn cancel_for_pan(&self, id: PointerId, at: (f32, f32)) -> Result<(), Error> {
        let input = PointerInput {
            pointer_type: PointerType::Touch,
            ..PointerInput::touch(id, PointerInputKind::Cancel, at.0, at.1)
        };
        self.dispatch_input_step(input, true, false)
    }

    /// Bring hover up to date where the content moved under a resting mouse:
    /// boundary events at its last point, without a movement. Pinned Chromium
    /// 147 does so after a layout or a scroll (`hover.json`), also while a
    /// button is held, and where a range that the mouse holds was disabled.
    /// Whether anything was sent or left.
    pub(crate) fn refresh_hover(&self) -> Result<bool, Error> {
        let mouse = PointerId::MOUSE.engine();
        let (moved, closed) = self.with_engine_mut(|engine| {
            Ok((
                engine.take_content_moved(),
                engine.holds_closed_range(mouse),
            ))
        })?;
        if !(moved || closed) || self.drag_active() || self.has_open_popup() {
            return Ok(false);
        }
        let Some(step) = self.resting_mouse()? else {
            return Ok(false);
        };
        self.rehover(&step)
    }
}

#[cfg(test)]
mod tests {
    use super::last_slope;

    /// Speeds that `flings.json` implies: a fling's reach is 1000 px times
    /// the square of its speed over 2300 px/s, less 5 ms of movement that
    /// Chromium adds in advance.
    #[test]
    fn the_last_slope_is_the_speed_chromium_flings_with() {
        let flings: serde_json::Value = serde_json::from_str(include_str!(
            "../../../tests/fidelity/fixtures/touch-and-caret-v1/flings.json"
        ))
        .unwrap();
        for (name, tolerance) in [
            ("path_faster", 5.0),
            ("path_sudden", 20.0),
            ("path_bump", 10.0),
            ("path_long_faster", 10.0),
            ("path_long", 5.0),
            ("path_two", 20.0),
            ("path_three", 5.0),
        ] {
            let steps = flings["scales"]["1"][name].as_array().unwrap();
            let moves: Vec<f64> = steps[1]["action"][3]
                .as_array()
                .unwrap()
                .iter()
                .map(|step| step.as_f64().unwrap())
                .collect();
            let mut place = 0.0;
            let mut points = vec![(0.0, 0.0)];
            for (index, step) in moves.iter().enumerate() {
                place += step;
                points.push(((index + 1) as f64 * 0.01, place));
            }
            let last = points[points.len() - 1].0;
            points.retain(|(time, _)| last - time < 0.1001);
            for point in &mut points {
                point.0 -= last;
            }
            let end = steps[steps.len() - 1]["offsets"]["outer"][1]
                .as_f64()
                .unwrap();
            let reach = end - (place - 15.0);
            let (square, linear) = (1000.0 / (2300.0 * 2300.0), 0.005);
            let chromium =
                (-linear + f64::sqrt(linear * linear + 4.0 * square * reach)) / (2.0 * square);
            let slope = last_slope(&points);
            assert!(
                (slope - chromium).abs() < tolerance,
                "{name}: {slope} against {chromium}"
            );
        }
    }
}
