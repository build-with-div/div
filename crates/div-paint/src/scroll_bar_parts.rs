//! Where the parts of a scroll box's scroll bars are, for painting them and
//! for finding the one under a pointer, and how a used part is drawn.
//!
//! The lengths are the ones that the painter's recorded frames show. What the
//! pointer does to a part's colour is recorded in
//! `tests/fidelity/fixtures/scroll-bar-v1` (`colours`).

use div_dom::{Document, NodeId, ScrollBarLook, ScrollBarPart};
use div_geometry::PhysicalOffset;
use div_layout::Fragment;
use div_style::{Color, ComputedStyle, Direction, ScrollbarWidth};
use skia_safe::Paint;

use super::{
    computed_control_borders, mac_scroll_bars, native_scrollbar_frame, native_scrollbar_proportion,
    native_textarea_can_resize, owned_element_scrollport, set_paint_css_color,
    ElementScrollbarPlacement,
};

/// One scroll bar of a scroll box.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ScrollBar {
    /// Whether it scrolls sideways.
    pub horizontal: bool,
    /// Its left edge, in device pixels from the scroll box's border box.
    pub left: f32,
    /// Its top edge, in device pixels from the scroll box's border box.
    pub top: f32,
    /// Its width, in device pixels.
    pub width: f32,
    /// Its height, in device pixels.
    pub height: f32,
    /// The length of each of its arrow buttons.
    button: f32,
    /// Where the thumb starts in the track, and its length. A bar that can't
    /// scroll has none.
    thumb: Option<(f32, f32)>,
    /// The room of the thumb in the track.
    room: f32,
    /// How far the box scrolls along the bar, in whole device pixels.
    range: f32,
    /// Whether it is drawn. An overlay bar is there only while it shows.
    pub shows: bool,
}

impl ScrollBar {
    /// Where a point is along the bar, from its start, and across it.
    fn along(&self, x: f32, y: f32) -> (f32, f32) {
        if self.horizontal {
            (x - self.left, y - self.top)
        } else {
            (y - self.top, x - self.left)
        }
    }

    fn length(&self) -> f32 {
        if self.horizontal {
            self.width
        } else {
            self.height
        }
    }

    fn thickness(&self) -> f32 {
        if self.horizontal {
            self.height
        } else {
            self.width
        }
    }

    /// The part at a point, in the coordinates of [`Self::left`]. A bar that
    /// can't scroll is all track.
    pub fn part_at(&self, x: f32, y: f32) -> Option<ScrollBarPart> {
        let (along, across) = self.along(x, y);
        if !(0.0..self.length()).contains(&along) || !(0.0..self.thickness()).contains(&across) {
            return None;
        }
        if along < self.button {
            return Some(ScrollBarPart::BackArrow);
        }
        if along >= self.length() - self.button {
            return Some(ScrollBarPart::ForwardArrow);
        }
        let Some((start, length)) = self.thumb else {
            return Some(ScrollBarPart::TrackAfter);
        };
        let in_track = along - self.button;
        Some(if in_track < start {
            ScrollBarPart::TrackBefore
        } else if in_track < start + length {
            ScrollBarPart::Thumb
        } else {
            ScrollBarPart::TrackAfter
        })
    }

    /// Where the thumb starts in the track, and its length, if there is one.
    pub(super) fn thumb_slot(&self) -> Option<(f32, f32)> {
        self.thumb
    }

    /// Whether the box can scroll along the bar.
    pub fn scrolls(&self) -> bool {
        self.range > 0.0
    }

    /// How far the box scrolls for each pixel that the thumb moves. 0 where
    /// the thumb has no room.
    pub fn scroll_per_pixel(&self) -> f64 {
        if self.room > 0.0 {
            f64::from(self.range) / f64::from(self.room)
        } else {
            0.0
        }
    }

    /// How far a point is beside the bar, in thicknesses of the bar.
    pub fn distance_beside(&self, x: f32, y: f32) -> f32 {
        let (_, across) = self.along(x, y);
        let thickness = self.thickness();
        (-across).max(across - thickness).max(0.0) / thickness.max(1.0)
    }

    /// How far the box is scrolled along the bar when the middle of the thumb
    /// is at a point, or as near as the track lets it, and where the middle is
    /// then along the bar, in the box's coordinates.
    pub fn scroll_with_thumb_at(&self, x: f32, y: f32) -> (f64, f64) {
        let bar = if self.horizontal { self.left } else { self.top };
        let half = self.thumb.map_or(0.0, |(_, length)| length / 2.0);
        let start = self.along(x, y).0 - self.button - half.floor();
        let start = start.clamp(0.0, self.room);
        (
            f64::from(start) * self.scroll_per_pixel(),
            f64::from(bar + self.button + start + half),
        )
    }
}

/// The length of an arrow button. The bar is whole device pixels long, also
/// when its box is not.
pub(super) fn button_length(length: f32, proportion: f32) -> f32 {
    (18.0 * proportion).round().min((length / 2.0).floor())
}

/// Where the thumb starts in the track of a bar, and its length. `total` is
/// the length of the content and `maximum` how far it scrolls.
pub(super) fn thumb_place(
    length: f32,
    button: f32,
    (total, maximum): (f32, f32),
    scroll: f32,
    proportion: f32,
) -> (f32, f32) {
    let track = (length - 2.0 * button).max(0.0);
    let thumb = (length / total.max(1.0) * track)
        .round()
        .max((17.0 * proportion).floor())
        .min(track);
    let place = if maximum > 0.0 {
        scroll.max(0.0) * (track - thumb) / maximum
    } else {
        0.0
    };
    let place = if place > 0.0 && place < 1.0 {
        1.0
    } else {
        place.trunc()
    };
    (place, thumb)
}

/// The scroll bars of `fragment`, a scroll box whose border box is at
/// `offset`, in whole device pixels: the vertical one, then the horizontal
/// one.
pub fn scroll_bars(
    doc: &Document,
    fragment: &Fragment,
    offset: PhysicalOffset,
) -> [Option<ScrollBar>; 2] {
    let node = doc.node(fragment.node_id);
    let viewport = fragment.viewport_scrollport;
    let Some(scrollport) = viewport.or_else(|| owned_element_scrollport(fragment)) else {
        return [None, None];
    };
    let style = match viewport {
        // The viewport's bars take their style from the element whose
        // `overflow` it has.
        Some(_) if doc.body_overflow_is_propagated() => {
            &doc.node(doc.body_element().unwrap_or(fragment.node_id))
                .style
        }
        Some(_) => {
            &doc.node(doc.document_element().unwrap_or(fragment.node_id))
                .style
        }
        None => fragment.layout_style(&node.style),
    };
    let placement = viewport.is_none().then(|| ElementScrollbarPlacement {
        border: computed_control_borders(style),
        offset,
        resizer: doc.scroll_bar_look() != ScrollBarLook::Fluent
            && native_textarea_can_resize(style),
    });
    let on_left = viewport.is_none()
        && style.writing_mode.is_horizontal()
        && style.direction == Direction::Rtl;
    let proportion = native_scrollbar_proportion(doc, style);
    let whole = |start: f32, size: f32| (start + size).round() - start.round();
    [false, true].map(|horizontal| {
        let (shown, client, content, at, scrolled, negative) = if horizontal {
            (
                scrollport.horizontal_scrollbar,
                (scrollport.client_rect.x(), scrollport.client_rect.width()),
                (scrollport.content_rect.x(), scrollport.content_rect.width()),
                offset.left,
                node.scroll_left,
                scrollport.negative_x,
            )
        } else {
            (
                scrollport.vertical_scrollbar,
                (scrollport.client_rect.y(), scrollport.client_rect.height()),
                (
                    scrollport.content_rect.y(),
                    scrollport.content_rect.height(),
                ),
                offset.top,
                node.scroll_top,
                scrollport.negative_y,
            )
        };
        if !shown {
            return None;
        }
        let frame = native_scrollbar_frame(scrollport, placement, horizontal, on_left);
        let (width, height) = (frame.width().to_f32(), frame.height().to_f32());
        let length = if horizontal { width } else { height };
        let look = doc.scroll_bar_look();
        let button = match look {
            ScrollBarLook::Fluent => button_length(length, proportion),
            // The bars of macOS have no arrows.
            ScrollBarLook::MacClassic | ScrollBarLook::MacOverlay => 0.0,
        };
        let total = content.1.to_f32();
        let maximum = (total - client.1.to_f32()).max(0.0);
        let scroll = if negative {
            scrolled + (client.0 - content.0).to_f32()
        } else {
            scrolled
        };
        let thumb = (maximum > 0.0).then(|| match look {
            ScrollBarLook::Fluent => {
                thumb_place(length, button, (total, maximum), scroll, proportion)
            }
            ScrollBarLook::MacClassic | ScrollBarLook::MacOverlay => {
                let visible = client.1.to_f32();
                mac_scroll_bars::thumb_place(
                    look,
                    style.scrollbar_width == ScrollbarWidth::Thin,
                    length,
                    (visible, total),
                    scroll,
                    doc.zoomed(1.0),
                )
            }
        });
        let room = thumb.map_or(0.0, |(_, thumb)| (length - 2.0 * button - thumb).max(0.0));
        // Both ends of the scrollport are on whole pixels.
        let visible = whole((at + client.0).to_f32(), client.1.to_f32());
        let range = if maximum > 0.0 {
            (total.round() - visible).max(0.0)
        } else {
            0.0
        };
        Some(ScrollBar {
            horizontal,
            left: frame.x().to_f32(),
            top: frame.y().to_f32(),
            width,
            height,
            button,
            thumb,
            room,
            range,
            shows: !look.is_overlay()
                || doc
                    .overlay_bars
                    .contains_key(&(fragment.node_id, horizontal)),
        })
    })
}

/// The part of one bar that is drawn as used, and its colour.
pub(super) struct UsedPart {
    part: Option<ScrollBarPart>,
    color: Paint,
}

impl UsedPart {
    /// The used part of a bar of `node`. The user's own colours and a page's
    /// `scrollbar-color` stay as they are.
    pub(super) fn of(
        doc: &Document,
        style: &ComputedStyle,
        node: NodeId,
        horizontal: bool,
    ) -> Self {
        let plain = doc.forced_colors.is_none() && style.scrollbar_thumb_color.is_none();
        let part = doc
            .scroll_bar_highlight
            .filter(|used| plain && used.node == node && used.horizontal == horizontal)
            .map(|used| used.part);
        let gray = if style.color_scheme.is_dark(doc.prefers_dark) {
            0xd1
        } else {
            0x63
        };
        let mut color = Paint::default();
        color.set_anti_alias(true);
        set_paint_css_color(&mut color, &Color::from_rgba8(gray, gray, gray, 255));
        Self { part, color }
    }

    /// The colours of the two arrows, the one at the start first.
    pub(super) fn arrows<'a>(&'a self, [back, forward]: [&'a Paint; 2]) -> [&'a Paint; 2] {
        [
            self.either(ScrollBarPart::BackArrow, back),
            self.either(ScrollBarPart::ForwardArrow, forward),
        ]
    }

    /// The colour of the thumb.
    pub(super) fn thumb<'a>(&'a self, color: &'a Paint) -> &'a Paint {
        self.either(ScrollBarPart::Thumb, color)
    }

    fn either<'a>(&'a self, part: ScrollBarPart, color: &'a Paint) -> &'a Paint {
        if self.part == Some(part) {
            &self.color
        } else {
            color
        }
    }
}
