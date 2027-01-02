//! Win32 accepts top-down BGRX rows. Convert a bounded band at a time
//! instead of retaining a second full-size bitmap for every window.
use crate::damage::{copy_rows, DamageHistory, DamageRect};
use crate::SoftwareFrame;
use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use windows_sys::Win32::Graphics::Gdi::{
    GetDC, ReleaseDC, SetDIBitsToDevice, BITMAPINFO, BITMAPINFOHEADER, BI_RGB, DIB_RGB_COLORS, HDC,
};
use winit::window::Window;

// One MiB holds 68 complete rows at 3840 pixels. A small edit
// usually fits in one transfer.
const PIXELS: usize = 256 * 1024;

#[derive(Default)]
pub(super) struct Bands {
    scratch: Vec<u32>,
    #[cfg(test)]
    pub(super) fail_after_band: bool,
}

impl Bands {
    #[cfg(test)]
    pub(super) fn wrote_in_bands(&self, width: u32, height: u32) -> bool {
        !self.scratch.is_empty()
            && self.scratch.len() <= PIXELS
            && (self.scratch.len() as u64) < u64::from(width) * u64::from(height)
    }

    /// The caller has checked the frame dimensions, stride and storage.
    /// On any failure the presenter will supply the entire frame through
    /// its regular software surface, even after a partial write.
    pub(super) fn present(
        &mut self,
        window: &Window,
        frame: &SoftwareFrame,
        history: &DamageHistory,
    ) -> bool {
        if frame.damage.as_ref().is_some_and(Vec::is_empty) && history.changed(frame).is_some() {
            return true;
        }
        let Ok(handle) = window.window_handle() else {
            return false;
        };
        let RawWindowHandle::Win32(raw) = handle.as_raw() else {
            return false;
        };
        let hwnd = raw.hwnd.get() as *mut _;
        // SAFETY: The window and its handle live through this call. The
        // client DC is used only on this event thread, then released here.
        let dc = unsafe { GetDC(hwnd) };
        if dc.is_null() {
            return false;
        }
        let ok = self.write(dc, frame, history);
        unsafe { ReleaseDC(hwnd, dc) };
        ok
    }

    fn write(&mut self, dc: HDC, frame: &SoftwareFrame, history: &DamageHistory) -> bool {
        if frame.width as usize > PIXELS || frame.height > i32::MAX as u32 {
            return false;
        }
        let Some(rects) = partial_damage(frame, history) else {
            return self.write_full(dc, frame);
        };
        for rect in rects {
            if !self.write_rect(dc, frame, rect) {
                return false;
            }
        }
        true
    }

    fn write_full(&mut self, dc: HDC, frame: &SoftwareFrame) -> bool {
        self.write_rect(
            dc,
            frame,
            DamageRect {
                x: 0,
                y: 0,
                width: frame.width,
                height: frame.height,
            },
        )
    }

    // Rects from the history are already clipped, nonempty and half-open.
    fn write_rect(&mut self, dc: HDC, frame: &SoftwareFrame, mut rect: DamageRect) -> bool {
        let width = rect.width as usize;
        let rows = (PIXELS / width) as u32;
        let size = width * rect.height.min(rows) as usize;
        if self.scratch.len() < size {
            if self
                .scratch
                .try_reserve_exact(size - self.scratch.len())
                .is_err()
            {
                return false;
            }
            self.scratch.resize(size, 0);
        }
        let mut info = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: rect.width as i32,
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB,
                ..Default::default()
            },
            ..Default::default()
        };
        while rect.height > 0 {
            let height = rect.height.min(rows);
            let band = DamageRect { height, ..rect };
            copy_rows::<0>(frame, band, &mut self.scratch, width);
            info.bmiHeader.biHeight = -(height as i32);
            // SAFETY: A live client DC and a 32-bit, uncompressed, top-down
            // image. Width * height u32s were just written. Each row is
            // DWORD-aligned and the image starts at its own scan line zero.
            let written = unsafe {
                SetDIBitsToDevice(
                    dc,
                    rect.x as i32,
                    rect.y as i32,
                    rect.width,
                    height,
                    0,
                    0,
                    0,
                    height,
                    self.scratch.as_ptr().cast(),
                    &info,
                    DIB_RGB_COLORS,
                )
            };
            if written != height as i32 {
                return false;
            }
            #[cfg(test)]
            if self.fail_after_band {
                return false;
            }
            rect.y += height;
            rect.height -= height;
        }
        true
    }
}

// Decide before the first native write. A list of overlapping
// rectangles can exceed the entire window, even when the last one
// alone puts it over. Both passes clip the same borrowed rectangles.
fn partial_damage<'a>(
    frame: &'a SoftwareFrame,
    history: &DamageHistory,
) -> Option<impl Iterator<Item = DamageRect> + 'a> {
    if frame.damage.as_ref()?.len() > 64 {
        return None;
    }
    let mut remaining = u64::from(frame.width) * u64::from(frame.height);
    for rect in history.changed(frame)? {
        let area = u64::from(rect.width) * u64::from(rect.height);
        remaining = remaining.checked_sub(area)?;
    }
    if remaining == 0 {
        return None;
    }
    history.changed(frame)
}

#[cfg(test)]
mod tests {
    use super::*;
    use div_geometry::ViewportMetrics;
    use std::ptr::null_mut;
    use windows_sys::Win32::Graphics::Gdi::{
        CreateCompatibleDC, CreateDIBSection, DeleteDC, DeleteObject, GdiFlush, SelectObject,
    };

    const W: u32 = 733;
    const H: u32 = 803;

    fn frame(seed: u8, damage: Option<Vec<DamageRect>>) -> SoftwareFrame {
        let stride = W as usize * 4 + 7;
        let pixels = (0..stride * H as usize)
            .map(|i| (i as u8).wrapping_mul(43).wrapping_add(seed))
            .collect::<Vec<_>>()
            .into();
        SoftwareFrame {
            width: W,
            height: H,
            stride,
            pixels,
            damage,
            viewport: ViewportMetrics::from_physical_size(W, H, 1.0).unwrap(),
        }
    }

    #[test]
    fn win32_checks_clipped_area_and_count_before_copying() {
        let mut history = DamageHistory::default();
        let pixel = DamageRect {
            x: W - 1,
            y: H - 1,
            width: 1,
            height: 1,
        };
        let mut next = frame(2, Some(vec![pixel]));
        assert!(partial_damage(&next, &history).is_none());
        history.presented(frame(1, None));
        let many = DamageRect {
            width: u32::MAX,
            height: u32::MAX,
            ..pixel
        };
        next.damage = Some(vec![many; 64]);
        assert_eq!(
            partial_damage(&next, &history).unwrap().collect::<Vec<_>>(),
            vec![pixel; 64]
        );
        next.damage = Some(vec![pixel; 65]);
        assert!(partial_damage(&next, &history).is_none());
        let most = DamageRect {
            x: 0,
            y: 0,
            width: W,
            height: H - 1,
        };
        next.damage = Some(vec![most, pixel, most]);
        assert!(partial_damage(&next, &history).is_none());
        next.damage = Some(vec![
            most,
            DamageRect {
                x: 0,
                width: W,
                ..pixel
            },
        ]);
        assert!(partial_damage(&next, &history).is_none());
        next.damage = Some(vec![]);
        assert_eq!(partial_damage(&next, &history).unwrap().count(), 0);
    }

    #[test]
    fn win32_bands_write_top_down_pixels_and_leave_undamaged_content_alone() {
        let region = vec![
            DamageRect {
                x: 12,
                y: 5,
                width: 709,
                height: H - 9,
            },
            DamageRect {
                x: W - 3,
                y: H - 4,
                width: u32::MAX,
                height: 99,
            },
            DamageRect {
                x: W,
                y: H - 1,
                width: 6,
                height: 1,
            },
        ];
        let mut expected = vec![0u32; (W * H) as usize];
        let mut transfer = Bands::default();
        let mut history = DamageHistory::default();
        let info = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: W as i32,
                biHeight: -(H as i32),
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB,
                ..Default::default()
            },
            ..Default::default()
        };
        // SAFETY: A private 32-bit DIB in a memory DC owned by this
        // thread. Each read follows a flush, covers exactly W*H pixels
        // and ends before any further drawing. Restore the original
        // bitmap before deleting the test bitmap and DC.
        unsafe {
            let dc = CreateCompatibleDC(null_mut());
            assert!(!dc.is_null());
            let mut data = null_mut();
            let bitmap = CreateDIBSection(dc, &info, DIB_RGB_COLORS, &mut data, null_mut(), 0);
            assert!(!bitmap.is_null() && !data.is_null());
            let prev = SelectObject(dc, bitmap);
            assert!(!prev.is_null());
            for (i, frame) in [
                frame(7, Some(vec![])),
                frame(29, Some(region)),
                frame(41, Some(vec![])),
                frame(53, None),
                frame(73, Some(vec![])),
                frame(
                    91,
                    Some(vec![
                        DamageRect {
                            x: 8,
                            y: 27,
                            width: 1,
                            height: 1
                        };
                        65
                    ]),
                ),
                frame(
                    111,
                    Some(vec![
                        DamageRect {
                            x: 5,
                            y: 2,
                            width: W - 8,
                            height: H - 5
                        };
                        3
                    ]),
                ),
            ]
            .into_iter()
            .enumerate()
            {
                if i == 4 {
                    history.window_sized(W - 1, H);
                }
                history.start();
                assert!(transfer.write(dc, &frame, &history));
                assert_ne!(GdiFlush(), 0);
                assert!(transfer.scratch.len() <= PIXELS);
                let target = std::slice::from_raw_parts(data.cast::<u32>(), expected.len());
                for (index, &actual) in target.iter().enumerate() {
                    let x = index as u32 % W;
                    let y = index as u32 / W;
                    if (i == 0 || i >= 3)
                        || (i == 1
                            && ((12..721).contains(&x) && (5..H - 4).contains(&y)
                                || x >= W - 3 && y >= H - 4))
                    {
                        let first = y as usize * frame.stride + 4 * x as usize;
                        let rgba = &frame.pixels[first..first + 4];
                        expected[index] = u32::from_be_bytes([0, rgba[0], rgba[1], rgba[2]]);
                    }
                    assert_eq!(
                        actual & 0xff_ffff,
                        expected[index],
                        "frame {i} at ({x}, {y})"
                    );
                }
                history.presented(frame);
            }
            assert_eq!(SelectObject(dc, prev), bitmap);
            assert_ne!(DeleteObject(bitmap), 0);
            assert_ne!(DeleteDC(dc), 0);
        }
    }
}
