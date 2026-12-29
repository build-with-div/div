//! `IntersectionObserver`: how much of an element shows in a scroller or in
//! the window (the W3C Intersection Observer specification).
//!
//! Observers, their targets and each target's last report live here; the
//! engine measures ([`div_engine::Engine::intersections`]).
//! [`Document::begin_frame`] measures after the layout it paints, and the
//! callbacks run in the next event turn, as the specification's "queue an
//! intersection observer task" has them.

use crate::document::{Document, DocumentInner};
use crate::element::Element;
use crate::style::Rect;
use crate::Error;
use div_engine::{
    Engine, IntersectionGeometry, IntersectionMargin, IntersectionMargins, IntersectionQuery,
};
use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};

/// What an [`IntersectionObserver`] looks through and when it reports, as the
/// DOM's `IntersectionObserverInit`.
#[derive(Debug, Clone, Default)]
pub struct IntersectionObserverInit {
    /// The scroller to look through. `None` is the window's viewport.
    pub root: Option<Element>,
    /// Grows (or with negative values shrinks) the root's box before it is
    /// compared: one to four lengths in whole `px` or `%`, in the order of the
    /// CSS `margin` property. Empty means no margin.
    pub root_margin: String,
    /// The same for every scroller from the target to the root, so that a
    /// target can be reported before it scrolls into one of them.
    pub scroll_margin: String,
    /// The visible shares, from 0 to 1, at which a target is reported. Empty
    /// means 0: when it starts and stops touching the root.
    pub thresholds: Vec<f64>,
}

/// One target's report, as the DOM's `IntersectionObserverEntry`. The
/// rectangles are in CSS pixels of the viewport.
#[derive(Debug, Clone)]
pub struct IntersectionObserverEntry {
    /// The observed element.
    pub target: Element,
    /// The time of the frame that measured, in milliseconds, as an animation
    /// frame callback receives it.
    pub time: f64,
    /// Whether the target shows in the root, or touches it, with at least the
    /// share of the lowest threshold.
    pub is_intersecting: bool,
    /// The share of the target's area that shows, from 0 to 1. A target
    /// without an area has 1 while it is in the root.
    pub intersection_ratio: f64,
    /// The target's border box.
    pub bounding_client_rect: Rect,
    /// The part of it that shows.
    pub intersection_rect: Rect,
    /// The root's box with its margin. Empty for a target that has no box in
    /// the root.
    pub root_bounds: Rect,
}

type Callback = dyn Fn(&[IntersectionObserverEntry], &IntersectionObserver);

struct Observation {
    target: Element,
    /// How many thresholds the last report had passed; `None` until the
    /// first, which is always made.
    last: Option<usize>,
}

pub(crate) struct ObserverInner {
    document: Weak<DocumentInner>,
    callback: Box<Callback>,
    root: Option<Element>,
    root_margin: IntersectionMargins,
    scroll_margin: IntersectionMargins,
    thresholds: Vec<f64>,
    observations: RefCell<Vec<Observation>>,
    records: RefCell<Vec<IntersectionObserverEntry>>,
}

/// Tells when elements scroll into view, for pictures that load late, lists
/// that load more at their end, and menus that mark the section being read.
///
/// The callback receives an entry for each target whose visible share passed
/// one of the thresholds, and one for every target when it is first observed.
/// It runs in the event turn after the frame that measured, with the document
/// current and untracked: it does not subscribe to the signals it reads.
///
/// `IntersectionObserver` is a handle: clones share one observer. When the
/// last handle is dropped, the observer stops observing.
///
/// ```no_run
/// use div::prelude::*;
///
/// # fn list() -> impl IntoView {
/// let page = create_signal(1);
/// let observer = IntersectionObserver::new(
///     &current_document(),
///     IntersectionObserverInit {
///         root_margin: "200px".into(),
///         ..Default::default()
///     },
///     move |entries, _| {
///         if entries.iter().any(|entry| entry.is_intersecting) {
///             page.update(|page| *page += 1);
///         }
///     },
/// )
/// .unwrap();
/// let watched = observer.clone();
/// on_cleanup(move || observer.disconnect());
/// view! {
///     <main>
///         <p>"Pages: " {page.get()}</p>
///         <div ref={move |end: &Element| watched.observe(end)}></div>
///     </main>
/// }
/// # }
/// ```
#[derive(Clone)]
pub struct IntersectionObserver {
    inner: Rc<ObserverInner>,
}

impl std::fmt::Debug for IntersectionObserver {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("IntersectionObserver")
            .field("targets", &self.inner.observations.borrow().len())
            .field("thresholds", &self.inner.thresholds)
            .finish()
    }
}

impl PartialEq for IntersectionObserver {
    fn eq(&self, other: &Self) -> bool {
        Rc::ptr_eq(&self.inner, &other.inner)
    }
}

impl Eq for IntersectionObserver {}

/// Read a `rootMargin` or `scrollMargin`: one to four `px` or `%` values.
fn parse_margin(text: &str) -> Option<IntersectionMargins> {
    let mut sides = Vec::new();
    for word in text.split_ascii_whitespace() {
        let number = |digits: &str| digits.parse::<f64>().ok().filter(|value| value.is_finite());
        let side = if let Some(digits) = word.strip_suffix('%') {
            IntersectionMargin::Percent(number(digits)?)
        } else {
            let split = word.len().checked_sub(2)?;
            let unit = word.get(split..)?;
            if !unit.eq_ignore_ascii_case("px") {
                return None;
            }
            // Chromium keeps whole pixels, rounded down.
            IntersectionMargin::Px(number(&word[..split])?.floor())
        };
        sides.push(side);
    }
    Some(match sides[..] {
        [] => IntersectionMargins::default(),
        [all] => [all; 4],
        [block, inline] => [block, inline, block, inline],
        [top, inline, bottom] => [top, inline, bottom, inline],
        [top, right, bottom, left] => [top, right, bottom, left],
        _ => return None,
    })
}

impl IntersectionObserver {
    /// Create an observer for targets in `document`.
    ///
    /// # Errors
    ///
    /// [`Error::InvalidArgument`] for a margin that is not one to four values
    /// in `px` or `%`, or a threshold outside 0 to 1, where the DOM throws a
    /// `SyntaxError` and a `RangeError`; an engine error for a root in another
    /// document.
    pub fn new(
        document: &Document,
        init: IntersectionObserverInit,
        callback: impl Fn(&[IntersectionObserverEntry], &IntersectionObserver) + 'static,
    ) -> Result<Self, Error> {
        if init
            .root
            .as_ref()
            .is_some_and(|root| !Rc::ptr_eq(&root.document.inner, &document.inner))
        {
            return Err(div_engine::EngineError::WrongDocument.into());
        }
        let margin = |text: &str| {
            parse_margin(text).ok_or(Error::InvalidArgument(
                "an intersection margin is one to four values in px or %",
            ))
        };
        let (root_margin, scroll_margin) =
            (margin(&init.root_margin)?, margin(&init.scroll_margin)?);
        let mut thresholds = init.thresholds;
        if thresholds
            .iter()
            .any(|threshold| !(0.0..=1.0).contains(threshold))
        {
            return Err(Error::InvalidArgument(
                "an intersection threshold is a number from 0 to 1",
            ));
        }
        // Shares have single precision, in the thresholds and in the reports.
        for threshold in &mut thresholds {
            *threshold = f64::from(*threshold as f32);
        }
        thresholds.sort_by(f64::total_cmp);
        if thresholds.is_empty() {
            thresholds.push(0.0);
        }
        let inner = Rc::new(ObserverInner {
            document: Rc::downgrade(&document.inner),
            callback: Box::new(callback),
            root: init.root,
            root_margin,
            scroll_margin,
            thresholds,
            observations: RefCell::default(),
            records: RefCell::default(),
        });
        document
            .inner
            .intersection_observers
            .borrow_mut()
            .observers
            .push(Rc::downgrade(&inner));
        Ok(Self { inner })
    }

    /// The thresholds in rising order.
    pub fn thresholds(&self) -> &[f64] {
        &self.inner.thresholds
    }

    /// The scroller this observer looks through, or `None` for the viewport.
    pub fn root(&self) -> Option<&Element> {
        self.inner.root.as_ref()
    }

    /// Observe `target`. Its first report comes with the next frame, whether
    /// it shows or not. Observing it again does nothing. A target that is
    /// [detached](Element::detach) is reported as not showing; one that is
    /// removed for good, or is of another document, is not observed.
    pub fn observe(&self, target: &Element) {
        let mut observations = self.inner.observations.borrow_mut();
        if observations
            .iter()
            .any(|observation| observation.target.handle == target.handle)
        {
            return;
        }
        observations.push(Observation {
            target: target.clone(),
            last: None,
        });
        drop(observations);
        if let Some(document) = self.inner.document.upgrade() {
            document
                .intersection_observers
                .borrow()
                .wants_frame
                .set(true);
        }
    }

    /// Stop observing `target`. A report that already waits still comes.
    pub fn unobserve(&self, target: &Element) {
        self.inner
            .observations
            .borrow_mut()
            .retain(|observation| observation.target.handle != target.handle);
    }

    /// Stop observing every target. Reports that already wait still come,
    /// unless [`Self::take_records`] takes them.
    pub fn disconnect(&self) {
        self.inner.observations.borrow_mut().clear();
    }

    /// Take the reports that wait for the callback, leaving none.
    pub fn take_records(&self) -> Vec<IntersectionObserverEntry> {
        std::mem::take(&mut *self.inner.records.borrow_mut())
    }

    /// Compare each target's measurement with its last report.
    fn record(&self, answers: &[IntersectionGeometry], time: f64) {
        let mut observations = self.inner.observations.borrow_mut();
        let mut records = self.inner.records.borrow_mut();
        for (observation, geometry) in observations.iter_mut().zip(answers) {
            let ratio = f64::from(geometry.ratio);
            let passed = if geometry.touches {
                let thresholds = &self.inner.thresholds;
                thresholds.partition_point(|threshold| *threshold <= ratio)
            } else {
                0
            };
            if observation.last.replace(passed) == Some(passed) {
                continue;
            }
            records.push(IntersectionObserverEntry {
                target: observation.target.clone(),
                time,
                is_intersecting: passed > 0,
                intersection_ratio: ratio,
                bounding_client_rect: geometry.target_rect,
                intersection_rect: geometry.intersection_rect,
                root_bounds: geometry.root_bounds,
            });
        }
    }

    /// The questions about the targets, without those that were removed for
    /// good and cannot be used any more.
    fn queries(&self, engine: &Engine) -> Vec<IntersectionQuery> {
        let mut observations = self.inner.observations.borrow_mut();
        observations.retain(|observation| engine.is_connected(observation.target.handle).is_ok());
        observations
            .iter()
            .map(|observation| IntersectionQuery {
                target: observation.target.handle,
                root: self.inner.root.as_ref().map(|root| root.handle),
                root_margin: self.inner.root_margin,
                scroll_margin: self.inner.scroll_margin,
            })
            .collect()
    }
}

/// A document's intersection observers, in creation order.
#[derive(Default)]
pub(crate) struct IntersectionObservers {
    observers: Vec<Weak<ObserverInner>>,
    /// Set when a target was added, so that the window runs a frame for it.
    wants_frame: Cell<bool>,
    /// The engine's stamp at the last measurement.
    measured: Cell<Option<[u64; 6]>>,
}

impl IntersectionObservers {
    /// Whether a report waits for the next event turn.
    pub(crate) fn has_records(&self) -> bool {
        self.observers
            .iter()
            .filter_map(Weak::upgrade)
            .any(|observer| !observer.records.borrow().is_empty())
    }

    /// How many observers, targets and reports it knows, for tests that look
    /// for leaks.
    #[cfg(feature = "testing")]
    pub(crate) fn retained(&self) -> usize {
        let inside: usize = (self.observers.iter())
            .filter_map(Weak::upgrade)
            .map(|observer| {
                observer.observations.borrow().len() + observer.records.borrow().len()
            })
            .sum();
        self.observers.len() + inside
    }
}

impl Document {
    /// Whether a new intersection observation waits for a frame.
    pub fn has_pending_intersection_observations(&self) -> bool {
        self.inner.intersection_observers.borrow().wants_frame.get()
    }

    fn live_intersection_observers(&self) -> Vec<IntersectionObserver> {
        let mut registry = self.inner.intersection_observers.borrow_mut();
        registry
            .observers
            .retain(|observer| observer.strong_count() > 0);
        registry
            .observers
            .iter()
            .filter_map(Weak::upgrade)
            .map(|inner| IntersectionObserver { inner })
            .collect()
    }

    /// The specification's "run the update intersection observations steps":
    /// measure every target and queue the reports that are due. Nothing is
    /// measured while nothing moved and no target is new.
    pub(crate) fn update_intersection_observations(&self, time: f64) -> Result<(), Error> {
        let added = self
            .inner
            .intersection_observers
            .borrow()
            .wants_frame
            .replace(false);
        let observers = self.live_intersection_observers();
        if observers.is_empty() {
            return Ok(());
        }
        let stamp = self.with_engine_mut(|engine| {
            engine.update()?;
            Ok(engine.intersection_stamp())
        })?;
        let last = self
            .inner
            .intersection_observers
            .borrow()
            .measured
            .replace(Some(stamp));
        if last == Some(stamp) && !added {
            return Ok(());
        }
        // The questions of all observers go together: the engine answers them
        // with one walk over the layout, and a list may have an observer for
        // each of its rows.
        let mut queries = Vec::new();
        let mut counts = Vec::with_capacity(observers.len());
        self.with_engine(|engine| {
            for observer in &observers {
                let own = observer.queries(engine);
                counts.push(own.len());
                queries.extend(own);
            }
        })?;
        if queries.is_empty() {
            return Ok(());
        }
        let answers = self.with_engine_mut(|engine| engine.intersections(&queries))?;
        let mut rest = answers.as_slice();
        for (observer, count) in observers.iter().zip(counts) {
            let (own, others) = rest.split_at(count);
            observer.record(own, time);
            rest = others;
        }
        Ok(())
    }

    /// Give each observer the reports that wait for it.
    pub(crate) fn deliver_intersection_records(&self) {
        if !self.inner.intersection_observers.borrow().has_records() {
            return;
        }
        for observer in self.live_intersection_observers() {
            let records = observer.take_records();
            if records.is_empty() {
                continue;
            }
            crate::panics::guard(
                Some(self),
                || "an IntersectionObserver callback".into(),
                || {
                    crate::context::with_document(self, || {
                        crate::runtime::untracked(|| (observer.inner.callback)(&records, &observer))
                    })
                },
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn margins_expand_like_the_margin_shorthand() {
        use IntersectionMargin::{Percent, Px};
        assert_eq!(parse_margin(""), Some([Px(0.0); 4]));
        assert_eq!(parse_margin("10px"), Some([Px(10.0); 4]));
        assert_eq!(
            parse_margin(" -1.5px  20% "),
            Some([Px(-2.0), Percent(20.0), Px(-2.0), Percent(20.0)])
        );
        assert_eq!(
            parse_margin("1px 2px 3PX"),
            Some([Px(1.0), Px(2.0), Px(3.0), Px(2.0)])
        );
        assert_eq!(
            parse_margin("1px 2px 3px 4%"),
            Some([Px(1.0), Px(2.0), Px(3.0), Percent(4.0)])
        );
        for wrong in [
            "10",
            "1em",
            "px",
            "%",
            "1px 1px 1px 1px 1px",
            "auto",
            "1px,2px",
            "é",
        ] {
            assert_eq!(parse_margin(wrong), None, "{wrong}");
        }
    }
}
