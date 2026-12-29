//! The destinations a Windows program has for diagnostics.

use windows_sys::Win32::{
    Foundation::INVALID_HANDLE_VALUE,
    Storage::FileSystem::{GetFileType, FILE_TYPE_DISK, FILE_TYPE_PIPE},
    System::Console::{
        AttachConsole, GetConsoleCP, GetStdHandle, ATTACH_PARENT_PROCESS, STD_ERROR_HANDLE,
    },
    UI::WindowsAndMessaging::{MessageBoxW, MB_ICONERROR, MB_OK},
};

/// Keep a console or a redirected stream. A GUI executable started from a
/// terminal can also use the parent's console without opening a new one.
pub fn connect_stderr() -> bool {
    // SAFETY: the standard handle is borrowed from the process. The console
    // calls take no pointers and only affect this process.
    unsafe {
        let handle = GetStdHandle(STD_ERROR_HANDLE);
        if !handle.is_null()
            && handle != INVALID_HANDLE_VALUE
            && matches!(GetFileType(handle), FILE_TYPE_DISK | FILE_TYPE_PIPE)
        {
            return true;
        }
        GetConsoleCP() != 0 || AttachConsole(ATTACH_PARENT_PROCESS) != 0
    }
}

/// Display an ownerless error dialog. During the event loop, call this
/// on a separate thread to avoid dispatching window events recursively.
pub fn show_error(message: &str) -> std::io::Result<()> {
    let text: Vec<_> = message.encode_utf16().chain([0]).collect();
    // SAFETY: both UTF-16 strings are terminated and live until the
    // synchronous call returns. There is no owner window.
    let result = unsafe {
        MessageBoxW(
            std::ptr::null_mut(),
            text.as_ptr(),
            windows_sys::w!("Application error"),
            MB_OK | MB_ICONERROR,
        )
    };
    if result == 0 {
        return Err(std::io::Error::last_os_error());
    }
    Ok(())
}
