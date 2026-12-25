//! A one-shot timer on the document's frame clock, for the tooltip's open
//! delay and the toast's auto-dismissal.
//!
//! `div::task::time::sleep` needs `divui`'s `async` feature and a running
//! event loop, which this crate and its headless tests do not have. This
//! timer instead asks for animation frames until the frame time reaches the
//! due time, so it runs wherever frames run and headless tests drive it with
//! `Document::begin_frame`. Its cost: while it is pending the document asks
//! for a frame every frame, and it fires on the first frame at or after the
//! due time rather than at the exact millisecond.

use std::cell::Cell;
use std::rc::Rc;

use div::prelude::current_document;

/// A pending callback. [`cancel`](Self::cancel) stops it; dropping the
/// handle does not.
#[derive(Clone, Debug)]
pub(crate) struct FrameTimer {
    cancelled: Rc<Cell<bool>>,
}

impl FrameTimer {
    /// Stop the callback if it has not run yet.
    pub(crate) fn cancel(&self) {
        self.cancelled.set(true);
    }
}

/// Run `callback` on the current document's first frame at least
/// `delay_ms` after the document's current time.
pub(crate) fn after(delay_ms: f64, callback: impl FnOnce() + 'static) -> FrameTimer {
    let start = current_document().get_time().unwrap_or(0.0);
    let cancelled = Rc::new(Cell::new(false));
    schedule(start + delay_ms, cancelled.clone(), Box::new(callback));
    FrameTimer { cancelled }
}

fn schedule(due_ms: f64, cancelled: Rc<Cell<bool>>, callback: Box<dyn FnOnce()>) {
    // The callback holds no document: frame callbacks run with their
    // document current, so it asks for the next frame through it.
    current_document().request_animation_frame(move |time_ms| {
        if cancelled.get() {
            return;
        }
        if time_ms >= due_ms {
            cancelled.set(true);
            callback();
        } else {
            schedule(due_ms, cancelled, callback);
        }
    });
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;
    use std::rc::Rc;

    use div::prelude::{with_document, Document};

    use super::*;

    #[test]
    fn fires_on_the_first_frame_at_the_due_time_and_cancels() {
        let document = Document::new(100, 100).unwrap();
        let fired = Rc::new(Cell::new(0));
        let count = fired.clone();
        with_document(&document, || {
            after(100.0, move || count.set(count.get() + 1));
        });
        document.begin_frame(50.0).unwrap();
        assert_eq!(fired.get(), 0);
        document.begin_frame(99.0).unwrap();
        assert_eq!(fired.get(), 0);
        document.begin_frame(100.0).unwrap();
        assert_eq!(fired.get(), 1);
        document.begin_frame(200.0).unwrap();
        assert_eq!(fired.get(), 1);

        let count = fired.clone();
        let timer = with_document(&document, || {
            after(10.0, move || count.set(count.get() + 1))
        });
        timer.cancel();
        document.begin_frame(300.0).unwrap();
        assert_eq!(fired.get(), 1);
    }
}
