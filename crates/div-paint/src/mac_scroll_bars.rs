//! The scroll bars of macOS, as pinned Chromium 147 draws them: those that
//! always show and take room, and those that lie over the content, show while
//! it scrolls and then fade.
//!
//! The numbers in this file are read off the pictures in
//! `tests/fidelity/fixtures/mac-scrollbars-v1` (ledger F0087). Lengths are in
//! CSS pixels unless they say otherwise.

use div_dom::{Document, NodeId, OverlayBar, ScrollBarLook, ScrollBarPart};
use div_geometry::{BoxStrut, PhysicalOffset};
use div_layout::{Fragment, ViewportScrollport};
use div_style::{Color, ComputedStyle, ScrollbarWidth};
use skia_safe::{Paint, RRect, Rect};

use super::{
    native_scrollbar_frame, native_scrollbar_grays, native_textarea_can_resize,
    set_paint_css_color, Canvas, ElementScrollbarPlacement,
};

/// The lengths of a bar.
struct Lengths {
    /// How long the thumb is at least, with what is between it and the ends
    /// of the bar.
    slot: f32,
    /// What is between the thumb and the ends of the bar, at most.
    inset: f32,
    /// How long the visible thumb is at least.
    thumb: f32,
    /// How long the bar of a visible thumb is at least, in device pixels at
    /// every scale.
    bar: f32,
}

fn lengths(look: ScrollBarLook, thin: bool) -> Lengths {
    let [slot, inset, thumb, bar] = match (look.is_overlay(), thin) {
        (true, _) => [26.0, 2.0, 18.0, 28.0],
        (false, false) => [20.0, 3.0, 18.0, 24.0],
        (false, true) => [16.0, 3.0, 16.0, 20.0],
    };
    Lengths {
        slot,
        inset,
        thumb,
        bar,
    }
}

/// Where the thumb is along a bar, and its length, in whole device pixels.
/// Both count what is between the thumb and the ends of the bar. `visible` is
/// how much of the `total` content shows, and `unit` a CSS pixel.
pub(super) fn thumb_place(
    look: ScrollBarLook,
    thin: bool,
    length: f32,
    (visible, total): (f32, f32),
    scroll: f32,
    unit: f32,
) -> (f32, f32) {
    let slot = (length * visible / total.max(1.0))
        .round()
        .max((lengths(look, thin).slot * unit).round())
        .min(length);
    let maximum = total - visible;
    let place = if maximum > 0.0 {
        (scroll.max(0.0) * (length - slot) / maximum).trunc()
    } else {
        0.0
    };
    (place, slot)
}

/// The colours of one bar.
struct Colors {
    thumb: Color,
    track: Color,
    /// The lines on the track at the content and at the outer edge. A track
    /// with the page's own colour has none.
    lines: Option<[Color; 2]>,
    /// The track gets lighter towards its start ([`LIGHT_START`]).
    light_start: bool,
}

/// The track under a light thumb: a grey and its opacity, up to a part of the
/// bar's length. What is left has the track's own colour.
const LIGHT_START: [(f32, u8, u8); 4] = [
    (0.07, 217, 40),
    (0.097, 213, 39),
    (0.25, 209, 39),
    (0.32, 208, 38),
];

fn gray(value: u8, alpha: u8) -> Color {
    Color::from_rgba8(value, value, value, alpha)
}

fn colors(doc: &Document, node: NodeId, style: &ComputedStyle, used: bool) -> Colors {
    let mut colors = if doc.forced_colors.is_some() {
        let (track, thumb) = native_scrollbar_grays(doc, style);
        Colors {
            thumb,
            track,
            lines: None,
            light_start: false,
        }
    } else if doc.scroll_bar_look().is_overlay() {
        if is_on_dark(doc, node, style) {
            Colors {
                thumb: gray(255, 128),
                track: gray(200, 38),
                lines: Some([gray(231, 51), gray(213, 41)]),
                light_start: true,
            }
        } else {
            Colors {
                thumb: gray(0, 128),
                track: gray(248, 195),
                lines: Some([gray(224, 251), gray(232, 196)]),
                light_start: false,
            }
        }
    } else if style.color_scheme.is_dark(doc.prefers_dark) {
        Colors {
            thumb: gray(if used { 147 } else { 107 }, 255),
            track: gray(44, 255),
            lines: Some([gray(61, 255), gray(81, 255)]),
            light_start: false,
        }
    } else {
        Colors {
            thumb: gray(if used { 125 } else { 193 }, 255),
            track: gray(250, 255),
            lines: Some([gray(232, 255), gray(237, 255)]),
            light_start: false,
        }
    };
    if let Some(thumb) = style.scrollbar_thumb_color {
        colors.thumb = thumb;
    }
    if let Some(track) = style.scrollbar_track_color {
        colors.track = track;
        colors.lines = None;
        colors.light_start = false;
    }
    colors
}

/// Whether an overlay thumb is light: on a background colour that is not
/// lighter than half, however transparent, and without one in a dark colour
/// scheme. The page's background can come from its body.
fn is_on_dark(doc: &Document, node: NodeId, style: &ComputedStyle) -> bool {
    let own = |style: &ComputedStyle| Some(style.background_color).filter(|color| color.a > 0.0);
    let background = if node == doc.root() {
        let of = |node: Option<NodeId>| own(&doc.node(node?).style);
        of(doc.document_element()).or_else(|| of(doc.body_element()))
    } else {
        own(style)
    };
    let Some(color) = background else {
        return if node == doc.root() {
            doc.document_element()
                .is_some_and(|root| doc.node(root).style.color_scheme.is_dark(doc.prefers_dark))
        } else {
            style.color_scheme.is_dark(doc.prefers_dark)
        };
    };
    let highest = color.r.max(color.g).max(color.b);
    let lowest = color.r.min(color.g).min(color.b);
    highest + lowest <= 1.0
}

/// How thick the thumb is, and how far it is from the outer edge, in device
/// pixels. A bar on the left is not a mirror image.
fn thumb_across(
    look: ScrollBarLook,
    thin: bool,
    on_left: bool,
    expansion: f32,
    unit: f32,
) -> (f32, f32) {
    let between = |from: f32, to: f32| ((from + (to - from) * expansion) * unit).floor();
    match (look.is_overlay(), thin) {
        (true, false) => (
            between(7.0, 11.0),
            ((if on_left { 3.0 } else { 2.0 }) * unit).floor(),
        ),
        (true, true) => (
            between(6.0, 9.0),
            if on_left {
                ((2.5 + 0.5 * expansion) * unit).round()
            } else {
                between(1.5, 2.0)
            },
        ),
        (false, false) => {
            let from_edge = if on_left { 4.0 } else { 3.0 };
            ((8.0 * unit).round(), (from_edge * unit).round())
        }
        (false, true) => {
            let from_edge = if on_left { 3.0 } else { 2.0 };
            ((6.0 * unit).round(), (from_edge * unit).round())
        }
    }
}

/// How far the thumb is from the ends of its slot, in device pixels.
fn thumb_inset(lengths: &Lengths, slot: f32, unit: f32) -> f32 {
    (lengths.inset * unit)
        .min((slot - lengths.thumb * unit) / 2.0)
        .round()
        .max(0.0)
}

fn faded(mut color: Color, opacity: f32) -> Color {
    color.a *= opacity;
    color
}

fn fill(canvas: &Canvas, rect: Rect, color: Color) {
    if rect.is_empty() || color.a <= 0.0 {
        return;
    }
    let mut paint = Paint::default();
    paint.set_anti_alias(false);
    set_paint_css_color(&mut paint, &color);
    canvas.draw_rect(rect, &paint);
}

/// Draw the bars of `scrollport`, the scrollport of a scroll box whose border
/// box is at `offset`.
pub(super) fn paint(
    canvas: &Canvas,
    fragment: &Fragment,
    doc: &Document,
    offset: PhysicalOffset,
    scrollport: ViewportScrollport,
    style: &ComputedStyle,
    on_left: bool,
    border: Option<BoxStrut>,
) {
    if !scrollport.horizontal_scrollbar && !scrollport.vertical_scrollbar {
        return;
    }
    let look = doc.scroll_bar_look();
    let node = fragment.node_id;
    let resizer = border.is_some() && native_textarea_can_resize(style);
    let placement = border.map(|border| ElementScrollbarPlacement {
        border,
        offset,
        resizer,
    });
    let bars = super::scroll_bars(doc, fragment, offset);
    let line = doc.zoomed(1.0).round().max(1.0);
    for bar in bars.into_iter().flatten() {
        let showing = if look.is_overlay() {
            match doc.overlay_bars.get(&(node, bar.horizontal)) {
                Some(showing) if bar.scrolls() => *showing,
                _ => continue,
            }
        } else {
            OverlayBar {
                opacity: 1.0,
                expansion: 1.0,
            }
        };
        let used = doc.scroll_bar_highlight.is_some_and(|used| {
            used.node == node
                && used.horizontal == bar.horizontal
                && used.part == ScrollBarPart::Thumb
        });
        let colors = colors(doc, node, style, used);
        let outer = Rect::from_xywh(
            offset.left.to_f32() + bar.left,
            offset.top.to_f32() + bar.top,
            bar.width,
            bar.height,
        );
        let with_track = showing.opacity * showing.expansion;
        if with_track > 0.0 {
            let rest = if colors.light_start {
                paint_light_start(canvas, outer, bar.horizontal, with_track)
            } else {
                outer
            };
            fill(canvas, rest, faded(colors.track, with_track));
            if let Some([inner, edge]) = colors.lines {
                let (at_content, at_edge) = lines(outer, bar.horizontal, on_left, line);
                fill(canvas, at_content, faded(inner, with_track));
                fill(canvas, at_edge, faded(edge, with_track));
            }
        }
        let Some((start, slot)) = bar.thumb_slot() else {
            continue;
        };
        let length = if bar.horizontal {
            bar.width
        } else {
            bar.height
        };
        let unit = doc.zoomed(1.0);
        let thin = style.scrollbar_width == ScrollbarWidth::Thin;
        let lengths = lengths(look, thin);
        if length < lengths.bar {
            continue;
        }
        let on_left = on_left && !bar.horizontal;
        let (thickness, from_edge) = thumb_across(look, thin, on_left, showing.expansion, unit);
        let inset = thumb_inset(&lengths, slot, unit);
        let thumb = if bar.horizontal {
            Rect::from_xywh(
                outer.left + start + inset,
                outer.bottom - from_edge - thickness,
                slot - 2.0 * inset,
                thickness,
            )
        } else {
            let left = if on_left {
                outer.left + from_edge
            } else {
                outer.right - from_edge - thickness
            };
            Rect::from_xywh(
                left,
                outer.top + start + inset,
                thickness,
                slot - 2.0 * inset,
            )
        };
        let mut paint = Paint::default();
        paint.set_anti_alias(true);
        set_paint_css_color(&mut paint, &faded(colors.thumb, showing.opacity));
        let radius = thumb.width().min(thumb.height()) / 2.0;
        canvas.draw_rrect(RRect::new_rect_xy(thumb, radius, radius), &paint);
    }
    let both = scrollport.horizontal_scrollbar && scrollport.vertical_scrollbar;
    if !(resizer || both && !look.is_overlay()) {
        return;
    }
    let frame = |horizontal| native_scrollbar_frame(scrollport, placement, horizontal, on_left);
    let thickness = scrollport.scrollbar_thickness.to_f32();
    // Without a second bar its frame is still where it would be.
    let corner = Rect::from_xywh(
        (offset.left + frame(false).x()).to_f32(),
        (offset.top + frame(true).y()).to_f32(),
        thickness,
        thickness,
    );
    if !look.is_overlay() {
        let colors = colors(doc, node, style, false);
        paint_corner(canvas, corner, &colors, on_left, line);
        if resizer {
            paint_resizer_frame(canvas, corner);
        }
    }
    if resizer {
        super::resizer::paint(canvas, doc, corner, on_left, 1.0);
    }
}

/// The lines around a resizer beside a bar, one device pixel thick.
fn paint_resizer_frame(canvas: &Canvas, corner: Rect) {
    let color = gray(217, 255);
    fill(
        canvas,
        Rect::new(corner.left, corner.top, corner.right, corner.top + 1.0),
        color,
    );
    fill(
        canvas,
        Rect::new(corner.left, corner.top, corner.left + 1.0, corner.bottom),
        color,
    );
}

/// Draw the lighter start of a track, and return the rest of it.
fn paint_light_start(canvas: &Canvas, outer: Rect, horizontal: bool, opacity: f32) -> Rect {
    let mut rest = outer;
    for (end, level, alpha) in LIGHT_START {
        let mut part = rest;
        if horizontal {
            part.right = outer.left + (outer.width() * end).round();
            rest.left = part.right;
        } else {
            part.bottom = outer.top + (outer.height() * end).round();
            rest.top = part.bottom;
        }
        fill(canvas, part, faded(gray(level, alpha), opacity));
    }
    rest
}

/// The line of a bar at the content, and the one at its outer edge.
fn lines(outer: Rect, horizontal: bool, on_left: bool, line: f32) -> (Rect, Rect) {
    if horizontal {
        (
            Rect::new(outer.left, outer.top, outer.right, outer.top + line),
            Rect::new(outer.left, outer.bottom - line, outer.right, outer.bottom),
        )
    } else {
        let left = Rect::new(outer.left, outer.top, outer.left + line, outer.bottom);
        let right = Rect::new(outer.right - line, outer.top, outer.right, outer.bottom);
        if on_left {
            (right, left)
        } else {
            (left, right)
        }
    }
}

/// The corner where two bars meet: the track, its outer lines, and the point
/// where the inner lines of the bars cross.
fn paint_corner(canvas: &Canvas, corner: Rect, colors: &Colors, on_left: bool, line: f32) {
    fill(canvas, corner, colors.track);
    let Some([inner, edge]) = colors.lines else {
        return;
    };
    let (at_content, at_edge) = lines(corner, false, on_left, line);
    fill(
        canvas,
        Rect::new(
            at_content.left,
            corner.top,
            at_content.right,
            corner.top + line,
        ),
        inner,
    );
    fill(canvas, at_edge, edge);
    fill(canvas, lines(corner, true, on_left, line).1, edge);
}
