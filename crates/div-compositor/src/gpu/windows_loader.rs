//! The application directory and PATH must never select the Vulkan loader.

use std::ffi::OsString;
use std::os::windows::ffi::OsStringExt;
use std::path::PathBuf;

#[link(name = "kernel32")]
extern "system" {
    fn GetSystemDirectoryW(buffer: *mut u16, capacity: u32) -> u32;
}

pub(super) fn system_loader() -> Result<PathBuf, String> {
    let mut buffer = vec![0u16; 260];
    loop {
        // SAFETY: the buffer is writable for exactly this many UTF-16 units.
        let len = unsafe { GetSystemDirectoryW(buffer.as_mut_ptr(), buffer.len() as u32) };
        if len == 0 {
            return Err(format!(
                "Windows system directory: {}",
                std::io::Error::last_os_error()
            ));
        }
        if len as usize >= buffer.len() {
            // On insufficient space Windows includes the terminator.
            buffer.resize(len as usize, 0);
            continue;
        }
        let directory = PathBuf::from(OsString::from_wide(&buffer[..len as usize]));
        if !directory.is_absolute() {
            return Err("Windows returned a relative system directory".into());
        }
        return Ok(directory.join("vulkan-1.dll"));
    }
}

#[test]
fn loader_has_a_fixed_absolute_path_even_if_vulkan_is_missing() {
    let path = system_loader().unwrap();
    assert!(path.is_absolute());
    assert_eq!(path.file_name().unwrap(), "vulkan-1.dll");
    assert_ne!(path.parent(), std::env::current_exe().unwrap().parent());
}
