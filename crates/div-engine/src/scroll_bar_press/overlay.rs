//! When the overlay scroll bars of macOS show.
//!
//! Recorded in pinned Chromium 147 on macOS, as the rest of
//! `tests/fidelity/fixtures/mac-scrollbars-v1` (ledger F0087):
//!
//! - a bar shows at once when its box scrolls along it, whoever scrolls it;
//! - half a second after the last scroll it fades within a quarter of a
//!   second. It stays while the mouse is on it or holds it;
//! - when the mouse moves onto a bar that shows, the bar gets wide and gets
//!   its track within a quarter of a second, and it stays so until it is gone;
//! - a hidden bar is not there for the mouse.

use super::{BarAt, Engine, NodeHandle, NodeId};
use div_dom::{OverlayBar, OverlayBars, ScrollBarLook};
use div_style::{Easing, InvalidationClass, Position};
use std::collections::HashSet;

/// How long a bar stays after its last scroll, in milliseconds.
const STAYS_MS: f64 = 500.0;
/// How long it takes to fade, and to get wide, in milliseconds.
const CHANGES_MS: f64 = 250.0;

/// A bar that shows.
#[derive(Debug, Clone, Copy)]
struct Showing {
    scroller: NodeHandle,
    horizontal: bool,
    /// Whether the mouse is on it.
    under_mouse: bool,
    /// The time of the first frame since nothing keeps it.
    alone_ms: Option<f64>,
    wide: Width,
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum Width {
    Thin,
    /// It gets wide with the next frame.
    Begins,
    /// The time of the first frame in which it got wider.
    Since(f64),
}

/// The overlay bars that show.
#[derive(Debug, Default)]
pub(super) struct Overlay {
    showing: Vec<Showing>,
    /// Where the mouse last was, in CSS pixels of the viewport.
    mouse: Option<(f32, f32)>,
}

fn progress(since: f64, now: f64) -> f64 {
    // `ease-in-out`.
    let easing = Easing::CubicBezier {
        x1: 0.42,
        y1: 0.0,
        x2: 0.58,
        y2: 1.0,
    };
    easing.sample(((now - since) / CHANGES_MS).clamp(0.0, 1.0))
}

impl Engine {
    /// Set how scroll bars look, and whether they take room.
    pub fn set_scroll_bar_look(&mut self, look: ScrollBarLook) {
        if self.document.scroll_bar_look() == look {
            return;
        }
        self.document.set_scroll_bar_look(look);
        self.scroll_bars.overlay = Overlay::default();
        self.mark_dirty(InvalidationClass::Intrinsic);
    }

    /// Say whether a press on the track brings the thumb there, where the
    /// system has a setting for it.
    pub fn set_scroll_bar_track_jumps(&mut self, jumps: bool) {
        self.scroll_bars.track_jumps = jumps;
    }

    /// Whether a press on the track of a scroll bar with these keys brings the
    /// thumb there: with Shift, and with the bars of macOS as its user chose,
    /// which Option turns around.
    pub fn scroll_bar_jumps_with(&self, shift: bool, option: bool) -> bool {
        match self.document.scroll_bar_look() {
            ScrollBarLook::Fluent => shift,
            ScrollBarLook::MacClassic | ScrollBarLook::MacOverlay => {
                self.scroll_bars.track_jumps != option
            }
        }
    }

    /// The box of `node` scrolled from an offset.
    pub(crate) fn show_overlay_bars(&mut self, node: NodeId, from: (f32, f32)) {
        if !self.document.scroll_bar_look().is_overlay() {
            return;
        }
        let Some(scroller) = self.node_handle(node) else {
            return;
        };
        let data = self.document.node(node);
        let moved = [
            (true, data.scroll_left != from.0),
            (false, data.scroll_top != from.1),
        ];
        for (horizontal, _) in moved.into_iter().filter(|(_, moved)| *moved) {
            let under_mouse = self.scroll_bars.overlay.mouse.is_some_and(|(x, y)| {
                let device = self.device_point(x, y);
                self.scroll_bars_near(node, device)
                    .is_some_and(|(bars, point)| {
                        bars.into_iter().flatten().any(|bar| {
                            bar.horizontal == horizontal && bar.part_at(point.0, point.1).is_some()
                        })
                    })
            });
            let showing = &mut self.scroll_bars.overlay.showing;
            let at = showing
                .iter()
                .position(|bar| bar.scroller == scroller && bar.horizontal == horizontal);
            let wide = at.map_or(Width::Thin, |at| showing.swap_remove(at).wide);
            showing.push(Showing {
                scroller,
                horizontal,
                under_mouse,
                alone_ms: None,
                wide,
            });
        }
        self.draw_overlay_bars();
    }

    /// The scroller whose overlay bar lies over `node` at a point of the
    /// viewport, in device pixels: the outermost one that shows one there.
    pub(crate) fn overlay_bar_over(&self, node: NodeId, x: f32, y: f32) -> Option<NodeId> {
        if self.document.overlay_bars.is_empty() {
            return None;
        }
        let shows = |scroller: NodeId| {
            [false, true].iter().any(|&horizontal| {
                let bar = (scroller, horizontal);
                self.document.overlay_bars.contains_key(&bar)
            }) && self
                .scroll_bars_near(scroller, (x, y))
                .is_some_and(|(bars, point)| {
                    let mut bars = bars.into_iter().flatten().filter(|bar| bar.shows);
                    bars.any(|bar| bar.part_at(point.0, point.1).is_some())
                })
        };
        let root = self.document.root();
        if shows(root) {
            return Some(root);
        }
        let mut found = None;
        let mut at = node;
        // The containing blocks: a box scrolls with them only.
        let mut skips = false;
        while !at.is_none() && at != root {
            let data = self.document.node(at);
            let position = data.style.position;
            if !skips || position != Position::Static {
                if shows(at) {
                    found = Some(at);
                }
                match position {
                    Position::Fixed => break,
                    Position::Absolute => skips = true,
                    _ => skips = false,
                }
            }
            at = data.parent;
        }
        found
    }

    /// The mouse left the window.
    pub(crate) fn mouse_left_overlay_bars(&mut self) {
        self.mouse_over_overlay_bar(None, None);
    }

    /// The mouse is at a point, on the bar `at` or on none.
    pub(super) fn mouse_over_overlay_bar(&mut self, point: Option<(f32, f32)>, at: Option<&BarAt>) {
        self.scroll_bars.overlay.mouse = point;
        if self.scroll_bars.overlay.showing.is_empty() {
            return;
        }
        let on = at.map(|at| (self.node_handle(at.scroller), at.bar.horizontal));
        for bar in &mut self.scroll_bars.overlay.showing {
            let now = on == Some((Some(bar.scroller), bar.horizontal));
            if now && bar.wide == Width::Thin {
                bar.wide = Width::Begins;
            }
            if bar.under_mouse != now {
                bar.alone_ms = None;
            }
            bar.under_mouse = now;
        }
        self.draw_overlay_bars();
    }

    /// The bar that the mouse holds, as its scroller and its direction.
    fn held_overlay_bar(&self) -> Option<(NodeHandle, bool)> {
        self.scroll_bars
            .held
            .filter(|held| !matches!(held.hold, super::Hold::Free))
            .map(|held| (held.scroller, held.horizontal))
    }

    /// Whether an overlay bar is to change with time.
    pub fn has_changing_scroll_bars(&self) -> bool {
        let held = self.held_overlay_bar();
        self.scroll_bars.overlay.showing.iter().any(|bar| {
            let kept = bar.under_mouse || held == Some((bar.scroller, bar.horizontal));
            let widens = match bar.wide {
                Width::Thin => false,
                Width::Begins => true,
                Width::Since(since) => self.animation_time_ms - since < CHANGES_MS,
            };
            !kept || widens
        })
    }

    /// Follow the time: bars get wide, fade and go.
    pub(crate) fn sample_overlay_bars(&mut self) {
        let now = self.animation_time_ms;
        let held = self.held_overlay_bar();
        self.scroll_bars.overlay.showing.retain_mut(|bar| {
            if bar.wide == Width::Begins {
                bar.wide = Width::Since(now);
            }
            if bar.under_mouse || held == Some((bar.scroller, bar.horizontal)) {
                bar.alone_ms = None;
                return true;
            }
            now - *bar.alone_ms.get_or_insert(now) < STAYS_MS + CHANGES_MS
        });
        self.draw_overlay_bars();
    }

    /// Bring what the document draws up to date.
    fn draw_overlay_bars(&mut self) {
        let now = self.animation_time_ms;
        let drawn: OverlayBars = self
            .scroll_bars
            .overlay
            .showing
            .iter()
            .filter_map(|bar| {
                let node = self.resolve(bar.scroller).ok()?;
                let faded = bar
                    .alone_ms
                    .map_or(0.0, |since| progress(since + STAYS_MS, now));
                let expansion = match bar.wide {
                    Width::Since(since) => progress(since, now),
                    Width::Thin | Width::Begins => 0.0,
                };
                Some((
                    (node, bar.horizontal),
                    OverlayBar {
                        opacity: 1.0 - faded as f32,
                        expansion: expansion as f32,
                    },
                ))
            })
            .collect();
        if drawn == self.document.overlay_bars {
            return;
        }
        let before = std::mem::replace(&mut self.document.overlay_bars, drawn);
        let changed = |now: &OverlayBars, then: &OverlayBars| {
            let other = now
                .iter()
                .filter(|(bar, look)| then.get(*bar) != Some(*look));
            other.map(|((node, _), _)| *node).collect::<HashSet<_>>()
        };
        let mut nodes = changed(&before, &self.document.overlay_bars);
        nodes.extend(changed(&self.document.overlay_bars, &before));
        for node in nodes {
            self.mark_dirty_node(InvalidationClass::Paint, node);
        }
    }
}
