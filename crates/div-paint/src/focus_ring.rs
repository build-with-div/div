//! `outline-style: auto`: the browser's focus ring.
//!
//! Pinned Chrome 147 draws a ring two CSS pixels wide in the outline's
//! colour, whatever `outline-width` says. The ring is centred on the border
//! box grown by `outline-offset`. A border of one pixel or more on all four
//! sides moves it one pixel inwards. Its corners follow `border-radius` plus
//! the offset, and are never sharper than three pixels.
//!
//! A second ring of one pixel lies around it, so that it shows on any ground:
//! white around the outline's colour. Where the element's `color-scheme` is
//! dark, the ring is white and the one around it dark, whatever the outline's
//! colour (ua-defaults-v1, cases `look-focus-*` and `dark-look-focus-*`).

use div_dom::{Document, NodeId};
use div_style::ComputedStyle;
use skia_safe::{paint::Style, Canvas, Color, Color4f, Paint, RRect, Rect, Vector};

/// The ring's width in CSS pixels.
const WIDTH: f32 = 2.0;
/// The smallest corner radius of the ring's centre line.
const MIN_RADIUS: f32 = 3.0;
/// The width of the ring around the ring.
const EDGE: f32 = 1.0;

/// The ring's centre line for a border box, and its corner radii.
pub(crate) fn outline(
    border_box: Rect,
    border_radii: [(f32, f32); 4],
    offset: f32,
    has_border: bool,
) -> RRect {
    let grow = offset - if has_border { 1.0 } else { 0.0 };
    let rect = border_box.with_outset((grow, grow));
    let radii = border_radii
        .map(|(x, y)| Vector::new((x + offset).max(MIN_RADIUS), (y + offset).max(MIN_RADIUS)));
    RRect::new_rect_radii(rect, &radii)
}

/// What a ring needs to know beside the style.
#[derive(Clone, Copy, Default)]
pub(crate) struct Look {
    prefers_dark: bool,
    /// The corners of a control in the browser's own look. Its ring has the
    /// same ones, however far it stands off.
    native_radius: Option<f32>,
}

impl Look {
    pub(crate) fn of(doc: &Document, node: NodeId) -> Self {
        Self {
            prefers_dark: doc.prefers_dark,
            native_radius: (!node.is_none())
                .then(|| crate::painter::native_ring_radius(doc, node))
                .flatten(),
        }
    }
}

/// Draw the focus ring of a box with this border box.
pub(crate) fn paint_for(
    canvas: &Canvas,
    style: &ComputedStyle,
    border_box: Rect,
    offset: f32,
    look: Look,
) {
    let border = [
        style.effective_border_top(),
        style.effective_border_right(),
        style.effective_border_bottom(),
        style.effective_border_left(),
    ];
    let has_border = border.iter().all(|width| *width >= 1);
    let radii = style.border_radii_for_box((border_box.width(), border_box.height()));
    let color = style.outline_color.resolve(&style.color);
    let mut ring = outline(border_box, radii, offset, has_border);
    if let Some(radius) = look.native_radius {
        let radius = radius.min(border_box.width() / 2.0);
        ring = RRect::new_rect_xy(ring.rect(), radius, radius);
    }
    let own = Color4f::new(color.r, color.g, color.b, color.a);
    let (color, edge) = if style.color_scheme.is_dark(look.prefers_dark) {
        // On macOS Chromium keeps the outline's color in the dark as well
        // (ua-defaults-v1, cases `dark-look-focus-*`).
        let color = if cfg!(target_os = "macos") {
            own
        } else {
            Color4f::from(Color::WHITE)
        };
        (color, Color4f::from(Color::from_rgb(16, 16, 16)))
    } else {
        (own, Color4f::from(Color::WHITE))
    };
    paint(canvas, &around(&ring), edge);
    paint(canvas, &ring, color);
}

/// The ring around a ring. Its corners are as round, not rounder.
fn around(ring: &RRect) -> RRect {
    use skia_safe::rrect::Corner::{LowerLeft, LowerRight, UpperLeft, UpperRight};
    let radii = [UpperLeft, UpperRight, LowerRight, LowerLeft].map(|corner| ring.radii(corner));
    RRect::new_rect_radii(ring.rect().with_outset((EDGE, EDGE)), &radii)
}

/// Draw the ring.
pub(crate) fn paint(canvas: &Canvas, ring: &RRect, color: skia_safe::Color4f) {
    let mut paint = Paint::new(color, None);
    paint.set_anti_alias(true);
    paint.set_style(Style::Stroke);
    paint.set_stroke_width(WIDTH);
    canvas.draw_rrect(ring, &paint);
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The green channel of the ring's top left corner, `COLUMNS` pixels wide.
    fn corner(radius: f32, offset: f32, has_border: bool) -> Vec<String> {
        const COLUMNS: usize = 9;
        let mut surface = skia_safe::surfaces::raster_n32_premul((60, 50)).unwrap();
        surface.canvas().clear(skia_safe::Color::WHITE);
        let border_box = Rect::from_xywh(12.0, 12.0, 30.0, 20.0);
        let ring = outline(border_box, [(radius, radius); 4], offset, has_border);
        paint(
            surface.canvas(),
            &ring,
            skia_safe::Color::from_rgb(16, 16, 16).into(),
        );
        let info = skia_safe::ImageInfo::new_n32_premul((60, 50), None);
        let mut bytes = vec![0u8; 60 * 50 * 4];
        assert!(surface.read_pixels(&info, &mut bytes, 240, (0, 0)));
        let inset = if has_border { 1.0 } else { 0.0 };
        let start = (12.0 - offset + inset - 1.0) as usize;
        (start..start + 4)
            .map(|y| {
                (start..start + COLUMNS)
                    .map(|x| format!("{:02x}", bytes[(y * 60 + x) * 4 + 1]))
                    .collect::<Vec<_>>()
                    .join(" ")
            })
            .collect()
    }

    /// Pixels of pinned Windows Chrome 147 at scale 1: a focused 30 by 20 box
    /// with `outline: -webkit-focus-ring-color auto 1px`.
    #[test]
    fn the_ring_has_chromes_pixels() {
        let square = [
            "ff b5 46 1e 10 10 10 10 10",
            "b7 10 10 10 10 10 10 10 10",
            "46 10 5e d7 ff ff ff ff ff",
            "21 10 d8 ff ff ff ff ff ff",
        ];
        let six = [
            "ff ff ff f0 84 51 24 10 10",
            "ff ff ba 25 10 10 10 10 10",
            "ff b8 10 10 58 cf f0 ff ff",
            "ef 25 10 7f ff ff ff ff ff",
        ];
        let eight = [
            "ff ff ff ff ff d3 90 5c 25",
            "ff ff ff f9 7d 11 10 10 10",
            "ff ff d9 35 10 1f 8b bb ec",
            "ff f7 30 10 54 e9 ff ff ff",
        ];
        assert_eq!(corner(0.0, 0.0, false), square);
        assert_eq!(corner(0.0, 0.0, true), square);
        assert_eq!(corner(0.0, -3.0, true), square);
        assert_eq!(corner(4.0, 2.0, false), six);
        assert_eq!(corner(2.0, 4.0, false), six);
        assert_eq!(corner(4.0, 4.0, false), eight);
    }
}
