//! Laying the open popups over a rendered frame.

#[cfg(any(
    all(feature = "linux", target_os = "linux"),
    all(feature = "macos", target_os = "macos"),
    all(feature = "windows", target_os = "windows")
))]
mod window;

use crate::document::Document;
use crate::Error;

/// The state of what a document shows, to find whether that changed.
pub(super) fn generations(engine: &div_engine::Engine) -> [u64; 5] {
    let generations = engine.dirty_generations();
    [
        generations.tree,
        generations.intrinsic,
        generations.layout,
        generations.paint,
        generations.compositing,
    ]
}

/// How far a popup's shadow reaches, in CSS pixels.
const SHADOW: f64 = 6.0;

/// An area of a frame, in its pixels: left, top, width and height.
type Area = (u32, u32, u32, u32);

/// A popup's id, the state of its document and the area it covers.
type DrawnPopup = (u64, [u64; 5], Area);

/// What the last frame had over it.
#[derive(Default)]
pub(super) struct Drawn {
    popups: Vec<DrawnPopup>,
}

/// The popups that were laid over a frame.
pub(crate) struct Overlaid {
    popups: Vec<DrawnPopup>,
}

/// A frame's pixels: rows of RGBA with premultiplied colours.
pub(crate) struct Pixels<'a> {
    /// Copied when a popup is drawn, if the compositor still has them.
    pub bytes: &'a mut div_compositor::PixelBuffer,
    pub width: u32,
    pub height: u32,
    pub stride: usize,
    pub scale: f64,
}

impl Document {
    /// Whether a frame would show other popups than the last one.
    pub(crate) fn popups_need_redraw(&self) -> bool {
        let popups = &self.inner.native_popups;
        let (open, drawn) = (popups.open.borrow(), popups.drawn.borrow());
        open.len() != drawn.popups.len()
            || open.iter().zip(&drawn.popups).any(|(popup, drawn)| {
                popup.id != drawn.0
                    || popup
                        .document
                        .with_engine(generations)
                        .map_or(true, |generations| generations != drawn.1)
            })
    }

    pub(crate) fn is_over_popup(&self, x: f32, y: f32) -> bool {
        self.popup_at(x, y).is_some()
    }

    /// The page with its popups as a PNG file.
    pub(crate) fn render_popups_to_png(&self) -> Result<Vec<u8>, Error> {
        let bitmap = self.render_to_bitmap()?;
        Ok(div_compositor::encode_png(
            &bitmap.pixels,
            bitmap.width,
            bitmap.height,
            bitmap.stride,
        )?)
    }

    /// Draw the open popups over a frame of this document.
    pub(crate) fn overlay_popups(&self, pixels: &mut Pixels<'_>) -> Result<Overlaid, Error> {
        let popups = &self.inner.native_popups;
        let open = popups.open.borrow().clone();
        let mut now = Vec::with_capacity(open.len());
        for popup in &open {
            popup.document.update_all()?;
            if self.popups_in_windows() {
                // Shown in windows of their own (`popup_windows`).
                let generations = popup.document.with_engine(generations)?;
                now.push((popup.id, generations, (0, 0, 0, 0)));
                continue;
            }
            let bitmap = popup.document.render_to_bitmap()?;
            let place = popup.place.get();
            let left = (f64::from(place.x) * pixels.scale).round() as u32;
            let top = (f64::from(place.y) * pixels.scale).round() as u32;
            let area = shade(pixels, (left, top, bitmap.width, bitmap.height));
            for row in 0..bitmap.height.min(pixels.height.saturating_sub(top)) {
                let columns = bitmap.width.min(pixels.width.saturating_sub(left)) as usize;
                let from = row as usize * bitmap.stride;
                let to = (top + row) as usize * pixels.stride + left as usize * 4;
                pixels.bytes[to..to + columns * 4]
                    .copy_from_slice(&bitmap.pixels[from..from + columns * 4]);
            }
            let generations = popup.document.with_engine(generations)?;
            now.push((popup.id, generations, area));
        }
        Ok(Overlaid { popups: now })
    }

    /// The window shows a frame with these popups. Returns the areas that
    /// changed since the frame before it.
    #[cfg_attr(not(feature = "desktop"), allow(dead_code))]
    pub(crate) fn note_drawn_popups(&self, overlaid: Overlaid) -> Vec<Area> {
        let now = overlaid.popups;
        let drawn = &self.inner.native_popups.drawn;
        let before = std::mem::replace(&mut drawn.borrow_mut().popups, now.clone());
        let mut changed = Vec::new();
        for (index, popup) in before.iter().enumerate() {
            if now.get(index) != Some(popup) {
                changed.push(popup.2);
            }
        }
        for (index, popup) in now.iter().enumerate() {
            if before.get(index) != Some(popup) {
                changed.push(popup.2);
            }
        }
        changed
    }
}

/// Darken the page around `popup`, and return what that and the popup cover.
fn shade(pixels: &mut Pixels<'_>, popup: Area) -> Area {
    let reach = (SHADOW * pixels.scale).ceil() as i64;
    let (left, top) = (i64::from(popup.0), i64::from(popup.1));
    let (right, bottom) = (left + i64::from(popup.2), top + i64::from(popup.3));
    let (width, height) = (i64::from(pixels.width), i64::from(pixels.height));
    let columns = (left - reach).max(0)..(right + reach).min(width);
    let rows = (top - reach).max(0)..(bottom + reach).min(height);
    let bytes: &mut [u8] = pixels.bytes;
    for y in rows.clone() {
        for x in columns.clone() {
            if (left..right).contains(&x) && (top..bottom).contains(&y) {
                continue;
            }
            let across = (left - x).max(x - right + 1).max(0) as f64;
            let down = (top - y).max(y - bottom + 1).max(0) as f64;
            let near = 1.0 - (across.hypot(down) / reach as f64).min(1.0);
            // At most a fifth of black, falling with the square of the distance.
            let kept = 255 - (near * near * 51.0).round() as u32;
            let at = y as usize * pixels.stride + x as usize * 4;
            for channel in &mut bytes[at..at + 3] {
                *channel = ((u32::from(*channel) * kept + 127) / 255) as u8;
            }
        }
    }
    (
        columns.start as u32,
        rows.start as u32,
        (columns.end - columns.start).max(0) as u32,
        (rows.end - rows.start).max(0) as u32,
    )
}
