//! Read the built demo using the Windows APIs that read executable resources.

#![cfg(all(windows, target_env = "msvc"))]

use std::ptr::null_mut;
use windows_sys::Win32::{
    Storage::FileSystem::{GetFileVersionInfoSizeW, GetFileVersionInfoW, VerQueryValueW},
    UI::Shell::ExtractIconExW,
};

#[test]
fn explorer_can_read_the_icon_and_file_details() {
    let path: Vec<_> = env!("CARGO_BIN_EXE_todo")
        .encode_utf16()
        .chain([0])
        .collect();
    // SAFETY: the path is terminated. With index -1 and no icon buffers
    // ExtractIconEx only counts groups. The version buffer has the exact
    // requested size and outlives all the strings read from it.
    unsafe {
        assert_eq!(
            ExtractIconExW(path.as_ptr(), -1, null_mut(), null_mut(), 0),
            1
        );
        let size = GetFileVersionInfoSizeW(path.as_ptr(), null_mut());
        assert_ne!(size, 0);
        let mut info = vec![0u8; size as usize];
        let data = info.as_mut_ptr().cast();
        assert_ne!(GetFileVersionInfoW(path.as_ptr(), 0, size, data), 0);
        let mut languages = null_mut();
        let mut bytes = 0;
        assert_ne!(
            VerQueryValueW(
                data,
                windows_sys::w!("\\VarFileInfo\\Translation"),
                &mut languages,
                &mut bytes,
            ),
            0
        );
        assert_eq!(bytes, 4);
        let pair = std::slice::from_raw_parts(languages.cast::<u16>(), 2);
        let table = format!("{:04X}{:04X}", pair[0], pair[1]);
        for (key, expected) in [
            ("CompanyName", "Div contributors"),
            ("ProductName", "Todo list"),
            ("FileDescription", "Todo list"),
            ("ProductVersion", env!("CARGO_PKG_VERSION")),
            ("FileVersion", env!("CARGO_PKG_VERSION")),
        ] {
            let query: Vec<_> = format!("\\StringFileInfo\\{table}\\{key}")
                .encode_utf16()
                .chain([0])
                .collect();
            let mut value = null_mut();
            let mut length = 0;
            assert_ne!(
                VerQueryValueW(data, query.as_ptr(), &mut value, &mut length),
                0,
                "{key}"
            );
            let text = std::slice::from_raw_parts(value.cast::<u16>(), length as usize);
            assert_eq!(
                String::from_utf16(text).unwrap(),
                format!("{expected}\0"),
                "{key}"
            );
        }
    }
}
