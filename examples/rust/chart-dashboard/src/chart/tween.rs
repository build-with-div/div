//! Numbers that move to their new values over a few frames.

use std::cell::Cell;
use std::rc::Rc;

use div::prelude::*;

/// How long a change takes, in milliseconds.
pub const DURATION: f64 = 450.0;

pub type Values = Rc<Vec<f64>>;

/// `target`'s values as they are drawn: after a change they ease from where
/// they are to the new ones. The first values, and values of another count,
/// start from `enter`. A person who asked for reduced motion sees the new
/// values at once.
pub fn tween(target: Memo<Values>, enter: impl Fn(&[f64]) -> Vec<f64> + 'static) -> Signal<Values> {
    let shown = create_signal(Rc::new(enter(&target.get_untracked())));
    // The change being drawn. A later one, and the end of the scope, end it.
    let current: Rc<Cell<u64>> = Rc::default();
    create_effect({
        let current = current.clone();
        move || {
            let to = target.get();
            let turn = current.get() + 1;
            current.set(turn);
            let mut from = shown.get_untracked();
            if from.len() != to.len() {
                from = Rc::new(enter(&to));
            }
            let still = current_document()
                .match_media("(prefers-reduced-motion: reduce)")
                .and_then(|query| query.matches())
                .unwrap_or(false);
            if still || from == to {
                shown.set(to);
            } else {
                let current = current.clone();
                let ended = move || current.get() != turn;
                step(shown, from, to, None, Rc::new(ended));
            }
        }
    });
    on_cleanup(move || current.set(u64::MAX));
    shown
}

/// Ask for a frame that draws the next values, and for the one after it
/// until the time is over. The first frame sets the start time.
fn step(
    shown: Signal<Values>,
    from: Values,
    to: Values,
    start: Option<f64>,
    ended: Rc<dyn Fn() -> bool>,
) {
    current_document().request_finite_animation_frame(move |time| {
        if ended() {
            return;
        }
        let start = start.unwrap_or(time);
        let progress = ((time - start) / DURATION).clamp(0.0, 1.0);
        if progress >= 1.0 {
            shown.set(to);
            return;
        }
        let eased = 1.0 - (1.0 - progress).powi(3);
        shown.set(Rc::new(
            from.iter()
                .zip(to.iter())
                .map(|(from, to)| from + (to - from) * eased)
                .collect(),
        ));
        step(shown, from, to, Some(start), ended);
    });
}
