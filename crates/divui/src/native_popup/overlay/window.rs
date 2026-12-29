//! Prepare only the popup pixels. The document underneath stays on the GPU.

use super::{generations, Document, Error, Overlaid, SHADOW};
use div_compositor::WindowOverlay;

impl Document {
    pub(crate) fn window_overlays(
        &self,
        scale: f64,
    ) -> Result<(Overlaid, Vec<WindowOverlay>), Error> {
        let open = self.inner.native_popups.open.borrow().clone();
        let mut popups = Vec::with_capacity(open.len());
        let mut overlays = Vec::new();
        for popup in open {
            popup.document.update_all()?;
            let area = if self.popups_in_windows() {
                (0, 0, 0, 0)
            } else {
                let bitmap = popup.document.render_to_bitmap()?;
                let place = popup.place.get();
                let x = (f64::from(place.x) * scale).round() as u32;
                let y = (f64::from(place.y) * scale).round() as u32;
                let reach = (SHADOW * scale).ceil() as u32;
                let (width, height, rgba) = popup_pixels(&bitmap, reach)?;
                let left =
                    i32::try_from(x).map_err(|_| Error::InvalidArgument("popup x"))? - reach as i32;
                let top =
                    i32::try_from(y).map_err(|_| Error::InvalidArgument("popup y"))? - reach as i32;
                overlays.push(
                    WindowOverlay::new((left, top), (width as i32, height as i32), &rgba)
                        .map_err(Error::Platform)?,
                );
                (
                    x.saturating_sub(reach),
                    y.saturating_sub(reach),
                    width,
                    height,
                )
            };
            popups.push((popup.id, popup.document.with_engine(generations)?, area));
        }
        Ok((Overlaid { popups }, overlays))
    }
}

fn popup_pixels(bitmap: &crate::Bitmap, reach: u32) -> Result<(u32, u32, Vec<u8>), Error> {
    let invalid = || Error::InvalidArgument("popup image too large");
    let margin = reach.checked_mul(2).ok_or_else(invalid)?;
    let dimension = |n: u32| {
        n.checked_add(margin)
            .filter(|&v| v <= i32::MAX as u32)
            .ok_or_else(invalid)
    };
    let (width, height) = (dimension(bitmap.width)?, dimension(bitmap.height)?);
    let stride = (width as usize).checked_mul(4).ok_or_else(invalid)?;
    let len = stride.checked_mul(height as usize).ok_or_else(invalid)?;
    let mut bytes = Vec::new();
    bytes.try_reserve_exact(len).map_err(|_| invalid())?;
    bytes.resize(len, 0);
    let right = reach + bitmap.width;
    let bottom = reach + bitmap.height;
    for (y, row) in (0..height).zip(bytes.chunks_exact_mut(stride)) {
        let inside = (reach..bottom).contains(&y);
        if inside {
            let start = (y - reach) as usize * bitmap.stride;
            row[reach as usize * 4..right as usize * 4]
                .copy_from_slice(&bitmap.pixels[start..start + bitmap.width as usize * 4]);
        }
        // The CPU overlay multiplies the destination by 255 - alpha.
        // Source-over black produces the same falloff without reading the page.
        let dy = reach.saturating_sub(y).max((y + 1).saturating_sub(bottom));
        let end = if inside { reach } else { width };
        for x in (0..end).chain((if inside { right } else { width })..width) {
            let dx = reach.saturating_sub(x).max((x + 1).saturating_sub(right));
            let near = 1.0 - (f64::from(dx).hypot(f64::from(dy)) / f64::from(reach)).min(1.0);
            row[x as usize * 4 + 3] = (near * near * 51.0).round() as u8;
        }
    }
    Ok((width, height, bytes))
}
