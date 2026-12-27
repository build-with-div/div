//! Showing and hiding a disclosure's panel, with or without a change of
//! height over time.
//!
//! A hidden panel has `hidden` and `display: none`, so it takes no space, no
//! focus and is not in the accessibility tree; its content stays built and
//! keeps its state. When the change is animated, the panel's height runs
//! from 0 to its content's height, or back, and a closing panel is hidden
//! when the animation ends. `prefers-reduced-motion` turns the animation
//! off.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use div::prelude::{current_document, with_document, Document, Element, WeakElement};
use div::typed_style::{
    parse_literal, AnimationOptions, Easing, FillMode, Keyframe, Keyframes, StyleProperty,
    StyleValue,
};
use div::AnimationId;

use super::roving_focus::set_attribute;
use super::timer::{after, FrameTimer};
use crate::css::set;

/// The time a panel takes to open or close, in milliseconds.
pub(crate) const REVEAL_MS: f64 = 200.0;

/// `ease-out`.
const EASE_OUT: Easing = Easing::CubicBezier {
    x1: 0.0,
    y1: 0.0,
    x2: 0.58,
    y2: 1.0,
};

/// A panel that opens and closes.
pub(crate) struct Reveal {
    panel: WeakElement,
    document: Document,
    animation: Cell<Option<AnimationId>>,
    hiding: RefCell<Option<FrameTimer>>,
}

impl Reveal {
    /// `panel`, which starts shown or hidden without an animation.
    pub(crate) fn new(panel: &Element, open: bool) -> Self {
        let reveal = Self {
            panel: panel.downgrade(),
            document: current_document(),
            animation: Cell::new(None),
            hiding: RefCell::new(None),
        };
        display(panel, open);
        reveal
    }

    /// Show or hide the panel.
    pub(crate) fn set_open(self: &Rc<Self>, open: bool, animated: bool) {
        let Some(panel) = self.panel.upgrade() else {
            return;
        };
        if let Some(timer) = self.hiding.borrow_mut().take() {
            timer.cancel();
        }
        // The height the panel has now, which is not its content's while an
        // animation runs.
        let shown = panel.get_attribute("hidden").ok().flatten().is_none();
        let animated = animated
            && panel.is_connected().unwrap_or(false)
            && !self.document.prefers_reduced_motion().unwrap_or(false);
        let current = if shown { height(&panel) } else { 0.0 };
        self.stop();
        if open {
            display(&panel, true);
        }
        let full = height(&panel);
        if !animated || full <= 0.0 {
            display(&panel, open);
            return;
        }
        let (from, to) = if open {
            (current, full)
        } else {
            (current, 0.0)
        };
        if from >= full && open {
            return;
        }
        set(&panel, &[("overflow", "hidden")]);
        self.run(&panel, from, to, !open);
        if !open {
            let weak = Rc::downgrade(self);
            let timer = with_document(&self.document, || {
                after(REVEAL_MS, move || {
                    let Some(reveal) = weak.upgrade() else {
                        return;
                    };
                    reveal.stop();
                    if let Some(panel) = reveal.panel.upgrade() {
                        display(&panel, false);
                    }
                })
            });
            *self.hiding.borrow_mut() = Some(timer);
        }
    }

    fn run(&self, panel: &Element, from: f32, to: f32, hold: bool) {
        let keyframes = Keyframes::new(vec![
            Keyframe::new(0.0, pixels(from)).easing(EASE_OUT),
            Keyframe::new(1.0, pixels(to)),
        ])
        .expect("two keyframes, at 0 and 1");
        let animation = panel
            .animate(
                StyleProperty::Height,
                keyframes,
                AnimationOptions {
                    duration_ms: REVEAL_MS,
                    // A closed panel keeps its end height until it is hidden.
                    fill: if hold {
                        FillMode::Forwards
                    } else {
                        FillMode::None
                    },
                    ..AnimationOptions::default()
                },
            )
            .expect("animate the panel's height");
        self.animation.set(Some(animation));
    }

    fn stop(&self) {
        if let Some(animation) = self.animation.take() {
            // It has ended already if its time ran out.
            let _ = self.document.cancel_animation(animation);
        }
    }
}

fn height(panel: &Element) -> f32 {
    panel
        .bounding_rect()
        .ok()
        .flatten()
        .map_or(0.0, |rect| rect.height)
}

fn pixels(value: f32) -> StyleValue {
    parse_literal(StyleProperty::Height, &format!("{value}px")).expect("a pixel height")
}

fn display(panel: &Element, open: bool) {
    if open {
        let _ = panel.remove_attribute("hidden");
        set(panel, &[("display", "block")]);
    } else {
        set_attribute(panel, "hidden", "");
        set(panel, &[("display", "none")]);
    }
}
