//! Resolve the current monitor's graphics adapter without loading a second
//! rendering API. A display change can race any query, so the identifier
//! is only a preference. Presentation support remains a separate check.
use std::num::NonZeroIsize;
use windows_sys::Win32::{
    Devices::Display::{
        DisplayConfigGetDeviceInfo, GetDisplayConfigBufferSizes, QueryDisplayConfig,
        DISPLAYCONFIG_DEVICE_INFO_GET_SOURCE_NAME, DISPLAYCONFIG_DEVICE_INFO_HEADER,
        DISPLAYCONFIG_MODE_INFO, DISPLAYCONFIG_PATH_INFO, DISPLAYCONFIG_SOURCE_DEVICE_NAME,
        QDC_ONLY_ACTIVE_PATHS,
    },
    Foundation::{ERROR_INSUFFICIENT_BUFFER, ERROR_SUCCESS, LUID},
    Graphics::Gdi::{
        GetMonitorInfoW, MonitorFromWindow, HMONITOR, MONITORINFOEXW, MONITOR_DEFAULTTONEAREST,
    },
};

pub(super) struct Display {
    window: NonZeroIsize,
    monitor: HMONITOR,
}

impl Display {
    pub(super) fn new(window: NonZeroIsize) -> Self {
        Self {
            window,
            monitor: nearest(window),
        }
    }

    pub(super) fn changed(&mut self) -> bool {
        let next = nearest(self.window);
        if next.is_null() || self.monitor == next {
            return false;
        }
        self.monitor = next;
        true
    }

    pub(super) fn adapter(&self) -> Option<[u8; 8]> {
        let mut info = MONITORINFOEXW::default();
        info.monitorInfo.cbSize = std::mem::size_of_val(&info) as u32;
        // SAFETY: MONITORINFOEXW starts with MONITORINFO, and cbSize covers
        // the whole object, including the device name.
        if unsafe { GetMonitorInfoW(self.monitor, std::ptr::from_mut(&mut info).cast()) } == 0 {
            return None;
        }
        for path in active_paths()? {
            let source = path.sourceInfo;
            let mut name = DISPLAYCONFIG_SOURCE_DEVICE_NAME {
                header: DISPLAYCONFIG_DEVICE_INFO_HEADER {
                    r#type: DISPLAYCONFIG_DEVICE_INFO_GET_SOURCE_NAME,
                    size: std::mem::size_of::<DISPLAYCONFIG_SOURCE_DEVICE_NAME>() as u32,
                    adapterId: source.adapterId,
                    id: source.id,
                },
                ..Default::default()
            };
            // SAFETY: the packet starts with the specified header. The
            // requested information is written into its fixed size buffer.
            if unsafe { DisplayConfigGetDeviceInfo(std::ptr::from_mut(&mut name).cast()) } == 0
                && same_name(&info.szDevice, &name.viewGdiDeviceName)
            {
                return Some(luid_bytes(source.adapterId));
            }
        }
        None
    }
}

fn nearest(window: NonZeroIsize) -> HMONITOR {
    // SAFETY: a native surface keeps its HWND alive during the query.
    unsafe { MonitorFromWindow(window.get() as _, MONITOR_DEFAULTTONEAREST) }
}

fn active_paths() -> Option<Vec<DISPLAYCONFIG_PATH_INFO>> {
    for _ in 0..2 {
        let (mut count, mut mode_count) = (0, 0);
        // SAFETY: both counts are writable for this call.
        let result = unsafe {
            GetDisplayConfigBufferSizes(QDC_ONLY_ACTIVE_PATHS, &mut count, &mut mode_count)
        };
        if result != ERROR_SUCCESS || count == 0 || mode_count == 0 {
            return None;
        }
        let mut paths = vec![DISPLAYCONFIG_PATH_INFO::default(); count as usize];
        let mut modes = vec![DISPLAYCONFIG_MODE_INFO::default(); mode_count as usize];
        // SAFETY: the arrays cover the supplied counts. Active paths
        // require a null topology pointer.
        let result = unsafe {
            QueryDisplayConfig(
                QDC_ONLY_ACTIVE_PATHS,
                &mut count,
                paths.as_mut_ptr(),
                &mut mode_count,
                modes.as_mut_ptr(),
                std::ptr::null_mut(),
            )
        };
        if result == ERROR_INSUFFICIENT_BUFFER {
            continue;
        }
        if result != ERROR_SUCCESS {
            return None;
        }
        paths.truncate(count as usize);
        return Some(paths);
    }
    None
}

fn same_name(a: &[u16], b: &[u16]) -> bool {
    fn name(s: &[u16]) -> &[u16] {
        &s[..s.iter().position(|&v| v == 0).unwrap_or(s.len())]
    }
    !name(a).is_empty() && name(a) == name(b)
}

fn luid_bytes(id: LUID) -> [u8; 8] {
    let mut bytes = [0; 8];
    bytes[..4].copy_from_slice(&id.LowPart.to_le_bytes());
    bytes[4..].copy_from_slice(&id.HighPart.to_le_bytes());
    bytes
}

#[test]
fn source_names_end_at_nul_and_adapter_bytes_preserve_sign_bit() {
    assert!(same_name(&[68, 49, 0, 1], &[68, 49, 0, 2]));
    assert!(!same_name(&[68, 49, 0], &[68, 49, 48, 0]));
    assert!(!same_name(&[0], &[0]));
    assert_eq!(
        luid_bytes(LUID {
            LowPart: 0x01020304,
            HighPart: i32::MIN
        }),
        [4, 3, 2, 1, 0, 0, 0, 128]
    );
}
