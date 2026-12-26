//! A focusable native scroller with overlay scrollbar indicators and dragging.

use std::cell::Cell;
use std::rc::Rc;

use div::prelude::*;
use div::{PointerId, ResizeObserver, ResizeObserverBox};

use crate::css::{element, set, set_color, set_transition, with_opacity};
use crate::landmark_parts::{decoration, name};
use crate::primitives::roving_focus::{is_primary_press, listen, set_attribute};
use crate::primitives::Direction;
use crate::states::{adopt_once, ring, theme_name, StateRules, When};
use crate::theme::look;

/// Which axes are available in a scroll area.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ScrollAxes {
    /// Vertical overflow (default).
    #[default]
    Vertical,
    /// Horizontal overflow.
    Horizontal,
    /// Both axes.
    Both,
}

div::stylesheet!(overlay {
    [data-slot="scroll-area-viewport"] { scrollbar-width: none; border-radius: inherit }
    [data-slot="scroll-area-scrollbar"] { opacity: 0; transition: opacity 150ms }
    [data-slot="scroll-area"]:hover > [data-slot="scroll-area-scrollbar"],
    [data-slot="scroll-area"]:focus-within > [data-slot="scroll-area-scrollbar"] { opacity: 1 }
});

/// A size-constrained scroll area. `label` names its keyboard-focusable region.
/// `css` sets the root's size constraints; without them it may grow to fit its children.
#[allow(non_snake_case)]
#[component]
pub fn ScrollArea(
    #[prop(into)] label: String,
    #[prop(optional)] axes: ScrollAxes,
    #[prop(optional)] dir: Direction,
    #[prop(optional)] css: &'static [(&'static str, &'static str)],
    children: Vec<ViewNode>,
) -> ViewNode {
    let doc = current_document();
    let root = element("div", "scroll-area", &[("position", "relative")]);
    set(&root, css);
    let vertical = axes != ScrollAxes::Horizontal;
    let horizontal = axes != ScrollAxes::Vertical;
    let viewport = element(
        "div",
        "scroll-area-viewport",
        &[
            ("height", "100%"),
            ("width", "100%"),
            ("overflow-x", if horizontal { "auto" } else { "hidden" }),
            ("overflow-y", if vertical { "auto" } else { "hidden" }),
        ],
    );
    name(&viewport, &label);
    set_attribute(&viewport, "dir", dir.name());
    set_attribute(&viewport, "role", "region");
    crate::landmark_parts::role(&viewport, div::AccessibilityRole::Region);
    set_attribute(&viewport, "tabindex", "0");
    let theme = look();
    StateRules::default()
        // `focus-visible:outline-1` in the base layer's `outline-ring/50`.
        .rule(&[], |r| r.set("outline-style", "none"))
        .rule(&[When::FocusVisible], |r| {
            r.shadow(vec![ring(with_opacity(theme.ring, 50))])
                .set("outline-style", "solid")
                .set("outline-width", "1")
                .set("outline-color", with_opacity(theme.ring, 50))
        })
        .apply(
            &viewport,
            &format!("div-scroll-area-viewport-{}", theme_name(theme)),
        );
    // `transition-[color,box-shadow]`.
    set_transition(&viewport, "color, box-shadow");
    let content = element("div", "scroll-area-content", &[]);
    if horizontal {
        set(&content, &[("width", "max-content"), ("min-width", "100%")]);
    }
    for child in children {
        mount_view(&content, child);
    }
    viewport
        .append_child(&content)
        .expect("attach scrolling content");
    root.append_child(&viewport).expect("attach viewport");
    let mut bars = Vec::new();
    if vertical {
        bars.push(bar(&root, &viewport, true, horizontal, dir));
    }
    if horizontal {
        bars.push(bar(&root, &viewport, false, vertical, dir));
    }
    let weak = viewport.downgrade();
    let update = Rc::new(move || {
        if let Some(viewport) = weak.upgrade() {
            for bar in &bars {
                bar.update(&viewport);
            }
        }
    });
    let scroll = update.clone();
    listen(&viewport, "scroll", move |_| scroll());
    let observer = ResizeObserver::new(&doc, move |_, _| update());
    observer.observe(&viewport, ResizeObserverBox::BorderBox);
    observer.observe(&content, ResizeObserverBox::BorderBox);
    on_cleanup(move || observer.disconnect());
    adopt_once("div-scroll-area", &overlay::SHEET);
    ViewNode::Element(root)
}

/// The scrollbar's `p-px`.
const TRACK_PADDING: f32 = 1.0;

/// `share` of the track inside its padding, plus `offset` pixels, as a CSS
/// length.
fn along_track(share: f64, offset: f32) -> String {
    let pixels = f64::from(offset) - share * f64::from(2.0 * TRACK_PADDING);
    format!("calc({}% + {pixels}px)", share * 100.0)
}

#[derive(Clone)]
struct Bar {
    track: WeakElement,
    thumb: WeakElement,
    vertical: bool,
    rtl: bool,
}

impl Bar {
    fn scroll(&self, viewport: &Element) -> Option<(f64, f64, f64)> {
        let m = viewport.scroll_metrics().ok().flatten()?;
        if self.vertical {
            Some((
                m.client_height,
                m.scroll_height,
                viewport.scroll_top().ok()?,
            ))
        } else {
            Some((m.client_width, m.scroll_width, viewport.scroll_left().ok()?))
        }
    }

    fn update(&self, viewport: &Element) {
        let (Some(track), Some(thumb), Some((client, total, offset))) = (
            self.track.upgrade(),
            self.thumb.upgrade(),
            self.scroll(viewport),
        ) else {
            return;
        };
        if client <= 0.0 || total <= client {
            set(&track, &[("display", "none")]);
            return;
        }
        set(&track, &[("display", "block")]);
        let size = client / total;
        let position = if self.rtl {
            1.0 - size + offset / total
        } else {
            offset / total
        };
        let position = position.clamp(0.0, 1.0 - size);
        let (dimension, edge) = if self.vertical {
            ("height", "top")
        } else {
            ("width", "left")
        };
        set(
            &thumb,
            &[
                (dimension, &along_track(size, 0.0)),
                (edge, &along_track(position, TRACK_PADDING)),
            ],
        );
    }

    fn move_to(&self, viewport: &Element, event: &Event, grabbed: f64) {
        let (Some(track), Some((client, total, _))) = (self.track.upgrade(), self.scroll(viewport))
        else {
            return;
        };
        let Some(rect) = track.bounding_rect().ok().flatten() else {
            return;
        };
        let (at, length) = if self.vertical {
            (event.mouse_y - rect.y, rect.height)
        } else {
            (event.mouse_x - rect.x, rect.width)
        };
        // The thumb moves inside the track's padding.
        let (at, length) = (at - TRACK_PADDING, length - 2.0 * TRACK_PADDING);
        if length <= 0.0 || total <= client {
            return;
        }
        let thumb_size = client / total * f64::from(length);
        let max = total - client;
        let offset = ((f64::from(at) - grabbed * thumb_size) / (f64::from(length) - thumb_size))
            .clamp(0.0, 1.0)
            * max;
        let result = if self.vertical {
            viewport.scroll_to(viewport.scroll_left().unwrap_or(0.0), offset)
        } else {
            viewport.scroll_to(
                if self.rtl { offset - max } else { offset },
                viewport.scroll_top().unwrap_or(0.0),
            )
        };
        if result.is_ok() {
            self.update(viewport);
        }
    }
}

fn bar(root: &Element, viewport: &Element, vertical: bool, both: bool, dir: Direction) -> Bar {
    let track = element(
        "div",
        "scroll-area-scrollbar",
        &[
            ("position", "absolute"),
            ("display", "none"),
            ("user-select", "none"),
            ("touch-action", "none"),
        ],
    );
    let side = if dir == Direction::Rtl {
        "left"
    } else {
        "right"
    };
    let other = if side == "left" { "right" } else { "left" };
    if vertical {
        set(
            &track,
            &[
                ("width", "10px"),
                (side, "0px"),
                ("top", "0px"),
                ("bottom", if both { "10px" } else { "0px" }),
            ],
        );
    } else {
        set(
            &track,
            &[
                ("height", "10px"),
                ("bottom", "0px"),
                (other, "0px"),
                (side, if both { "10px" } else { "0px" }),
            ],
        );
    }
    set_attribute(
        &track,
        "data-orientation",
        if vertical { "vertical" } else { "horizontal" },
    );
    decoration(&track);
    let thumb = element(
        "div",
        "scroll-area-thumb",
        &[("position", "absolute"), ("border-radius", "9999px")],
    );
    // The track's 10px less a transparent 1px `border-l` (or `border-t`) and
    // the padding on both sides.
    if vertical {
        set(&thumb, &[("width", "7px"), ("left", "2px")]);
    } else {
        set(&thumb, &[("height", "7px"), ("top", "2px")]);
    }
    set_color(&thumb, "background-color", look().border);
    track.append_child(&thumb).expect("attach scrollbar thumb");
    root.append_child(&track).expect("attach scrollbar");
    let bar = Bar {
        track: track.downgrade(),
        thumb: thumb.downgrade(),
        vertical,
        rtl: !vertical && dir == Direction::Rtl,
    };
    let drag = Rc::new(Cell::new(None::<(PointerId, f64)>));
    let weak = viewport.downgrade();
    let press = bar.clone();
    let active = drag.clone();
    listen(&track, "pointerdown", move |event| {
        if !is_primary_press(event) || active.get().is_some() {
            return;
        }
        let (Some(info), Some(track), Some(viewport)) =
            (event.pointer_info(), press.track.upgrade(), weak.upgrade())
        else {
            return;
        };
        let grabbed = press
            .thumb
            .upgrade()
            .and_then(|thumb| thumb.bounding_rect().ok().flatten())
            .and_then(|rect| {
                let (at, length) = if vertical {
                    (event.mouse_y - rect.y, rect.height)
                } else {
                    (event.mouse_x - rect.x, rect.width)
                };
                (length > 0.0 && at >= 0.0 && at <= length).then(|| f64::from(at / length))
            })
            .unwrap_or(0.5);
        if track.set_pointer_capture(info.pointer_id).is_ok() {
            active.set(Some((info.pointer_id, grabbed)));
        }
        press.move_to(&viewport, event, grabbed);
    });
    let weak = viewport.downgrade();
    let movement = bar.clone();
    let active = drag.clone();
    listen(&track, "pointermove", move |event| {
        if let (Some(info), Some((pointer, grab)), Some(viewport)) =
            (event.pointer_info(), active.get(), weak.upgrade())
        {
            if pointer == info.pointer_id {
                movement.move_to(&viewport, event, grab);
            }
        }
    });
    for end in ["pointerup", "pointercancel", "lostpointercapture"] {
        let active = drag.clone();
        listen(&track, end, move |event| {
            if event
                .pointer_info()
                .is_some_and(|info| active.get().is_some_and(|drag| drag.0 == info.pointer_id))
            {
                active.set(None);
            }
        });
    }
    listen(&track, "mousedown", |event| event.prevent_default());
    bar
}
