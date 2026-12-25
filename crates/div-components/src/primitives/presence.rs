//! Keeping a closing part until its exit animation ends.
//!
//! A styled part may give its closing state an animation (shadcn's
//! `data-[state=closed]:animate-out`): the part has to stay rendered until
//! that animation ends, and only then be hidden or closed. When the part
//! has no animation, or is not rendered, it goes at once. This is the
//! behaviour Radix documents for its `Presence`, written here for Div: the
//! headless parts have no animation and close at once; the styled layer
//! adds the animation and the wait comes with it.

use std::cell::RefCell;
use std::rc::Rc;

use div::prelude::{Element, Event};
use div::typed_style::Display;
use div::ListenerHandle;

use super::timer::{after, FrameTimer};

/// Run `done` once `element`'s current animation ends or is cancelled, or
/// now when it has none. Call it right after the element's state became
/// closed: its computed style then names the exit animation.
///
/// `done` runs at most once. A caller that may have reopened the part in
/// the meantime checks its state in `done`: reopening replaces the exit
/// animation, which cancels it and so runs `done` early. A name alone does
/// not prove an animation runs (one that ended before keeps its name), so
/// `done` also runs once the longest named animation's delay and duration
/// have passed without an event. Call it with a current document.
pub(crate) fn after_exit(element: &Element, done: impl FnOnce() + 'static) {
    let (names, longest_ms) = exit_animations(element);
    if names.is_empty() {
        done();
        return;
    }
    let pending: Rc<RefCell<Option<Box<dyn FnOnce()>>>> =
        Rc::new(RefCell::new(Some(Box::new(done))));
    let handles: Rc<RefCell<Vec<ListenerHandle>>> = Rc::default();
    let timer: Rc<RefCell<Option<FrameTimer>>> = Rc::default();
    let finish = {
        let (pending, handles, timer) = (pending.clone(), handles.clone(), timer.clone());
        Rc::new(move || {
            let Some(done) = pending.borrow_mut().take() else {
                return;
            };
            for handle in handles.borrow_mut().drain(..) {
                let _ = handle.remove();
            }
            if let Some(timer) = timer.borrow_mut().take() {
                timer.cancel();
            }
            done();
        })
    };
    for kind in ["animationend", "animationcancel"] {
        let names = names.clone();
        let finish = finish.clone();
        let target = element.downgrade();
        let handle = element
            .on(kind, move |event: &Event| {
                // A child's animation bubbles here, and the opening
                // animation the exit replaced is cancelled: only the part's
                // own exit animation counts.
                let own = target.upgrade().is_some_and(|target| {
                    event
                        .target()
                        .is_some_and(|node| node.is_same_node(&target).unwrap_or(false))
                });
                let exit = event
                    .animation_info()
                    .is_some_and(|info| names.contains(&info.animation_name));
                if own && exit {
                    finish();
                }
            })
            .unwrap_or_else(|error| panic!("listen for {kind}: {error}"));
        handles.borrow_mut().push(handle);
    }
    // One frame over the longest animation, for an end that never comes.
    let finish_late = finish.clone();
    *timer.borrow_mut() = Some(after(longest_ms + 17.0, move || finish_late()));
}

/// The animations `element`'s computed style names, when it is rendered,
/// and the longest delay plus duration among them, in milliseconds.
fn exit_animations(element: &Element) -> (Rc<Vec<String>>, f64) {
    let rendered = element.is_connected().unwrap_or(false);
    let Some(style) = element
        .computed_style()
        .ok()
        .filter(|style| rendered && style.display != Display::None)
    else {
        return (Rc::default(), 0.0);
    };
    let names: Vec<String> = style
        .animation_name
        .values()
        .into_iter()
        .filter_map(|name| name.0)
        .collect();
    let (durations, delays) = (
        style.animation_duration.values(),
        style.animation_delay.values(),
    );
    // CSS repeats a shorter list to the number of names.
    let at = |list: &[div::typed_style::AnimationTime], index: usize| {
        list.get(index % list.len().max(1))
            .map_or(0.0, |time| time.0)
    };
    let longest = (0..names.len())
        .map(|index| at(&delays, index).max(0.0) + at(&durations, index))
        .fold(0.0, f64::max);
    (Rc::new(names), longest)
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;
    use std::rc::Rc;

    use div::prelude::*;

    use super::*;

    div::stylesheet!(probe {
        @keyframes div-presence-probe { to { opacity: 0 } }
        .div-presence-probe { animation: div-presence-probe 100ms }
    });

    fn page() -> (Document, Element) {
        let document = Document::new(200, 200).unwrap();
        let element = with_document(&document, || {
            document.adopt_stylesheet(&probe::SHEET).unwrap();
            let element = Element::create(&document, "div").unwrap();
            document.body().append_child(&element).unwrap();
            element
        });
        document.update_all().unwrap();
        (document, element)
    }

    #[test]
    fn without_an_animation_it_is_done_at_once() {
        let (_document, element) = page();
        let done = Rc::new(Cell::new(false));
        let seen = done.clone();
        after_exit(&element, move || seen.set(true));
        assert!(done.get());
    }

    #[test]
    fn with_an_animation_it_waits_for_the_end() {
        let (document, element) = page();
        element
            .add_class(probe::classes::div_presence_probe.as_ref())
            .unwrap();
        let done = Rc::new(Cell::new(0));
        let seen = done.clone();
        with_document(&document, || {
            after_exit(&element, move || seen.set(seen.get() + 1))
        });
        document.update_all().unwrap();
        assert_eq!(done.get(), 0, "still running");
        document.advance_time_by(50.0).unwrap();
        assert_eq!(done.get(), 0, "half way");
        document.advance_time_by(60.0).unwrap();
        assert_eq!(done.get(), 1, "ended");
        document.advance_time_by(200.0).unwrap();
        assert_eq!(done.get(), 1, "once");
    }

    #[test]
    fn a_child_animation_does_not_count() {
        let (document, element) = page();
        let child = Element::create(&document, "span").unwrap();
        element.append_child(&child).unwrap();
        element
            .add_class(probe::classes::div_presence_probe.as_ref())
            .unwrap();
        let done = Rc::new(Cell::new(false));
        let seen = done.clone();
        with_document(&document, || after_exit(&element, move || seen.set(true)));
        // The child's own animation, shorter than the parent's.
        child
            .animate(
                div::typed_style::StyleProperty::Opacity,
                div::typed_style::Keyframes::from_values(0.0_f32, 1.0_f32),
                div::typed_style::AnimationOptions {
                    duration_ms: 20.0,
                    ..Default::default()
                },
            )
            .unwrap();
        document.update_all().unwrap();
        document.advance_time_by(30.0).unwrap();
        assert!(!done.get(), "the child's end");
        document.advance_time_by(100.0).unwrap();
        assert!(done.get(), "the part's end");
    }

    #[test]
    fn the_cancelled_opening_animation_does_not_count() {
        let (document, element) = page();
        // The opening animation, which the exit animation replaces.
        element
            .animate(
                div::typed_style::StyleProperty::Opacity,
                div::typed_style::Keyframes::from_values(0.0_f32, 1.0_f32),
                div::typed_style::AnimationOptions {
                    duration_ms: 1000.0,
                    ..Default::default()
                },
            )
            .unwrap();
        element
            .add_class(probe::classes::div_presence_probe.as_ref())
            .unwrap();
        let done = Rc::new(Cell::new(false));
        let seen = done.clone();
        with_document(&document, || after_exit(&element, move || seen.set(true)));
        document.update_all().unwrap();
        document.advance_time_by(50.0).unwrap();
        assert!(!done.get(), "half way");
        document.advance_time_by(60.0).unwrap();
        assert!(done.get(), "the exit's end");
    }

    #[test]
    fn the_longest_named_animation_bounds_the_wait() {
        let (_document, element) = page();
        element
            .add_class(probe::classes::div_presence_probe.as_ref())
            .unwrap();
        let (names, longest) = exit_animations(&element);
        assert_eq!(*names, ["div-presence-probe".to_owned()]);
        assert_eq!(longest, 100.0);
    }

    /// A name whose animation ended long ago runs no animation: the wait
    /// ends after its duration, on the frames that follow.
    #[test]
    fn an_ended_animation_does_not_hold_it_forever() {
        let (document, element) = page();
        element
            .add_class(probe::classes::div_presence_probe.as_ref())
            .unwrap();
        document.update_all().unwrap();
        document.begin_frame(500.0).unwrap();
        let done = Rc::new(Cell::new(false));
        let seen = done.clone();
        with_document(&document, || after_exit(&element, move || seen.set(true)));
        document.begin_frame(550.0).unwrap();
        assert!(!done.get(), "within its duration");
        document.begin_frame(700.0).unwrap();
        assert!(done.get(), "after it");
    }
}
