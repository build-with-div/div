//! The Win32 clipboard's Unicode text and HTML for the Windows desktop runtime.

use windows_sys::Win32::Foundation::{GlobalFree, HANDLE, HGLOBAL};
use windows_sys::Win32::System::DataExchange::{
    CloseClipboard, EmptyClipboard, GetClipboardData, IsClipboardFormatAvailable, OpenClipboard,
    RegisterClipboardFormatW, SetClipboardData,
};
use windows_sys::Win32::System::Memory::{
    GlobalAlloc, GlobalLock, GlobalSize, GlobalUnlock, GMEM_MOVEABLE,
};
use windows_sys::Win32::System::Ole::CF_UNICODETEXT;

use crate::clipboard_formats::{
    decode_windows_html, encode_windows_html, ClipboardContent, WINDOWS_HTML_FORMAT,
};

/// The clipboard is a process-global Win32 resource; this owns nothing.
pub(crate) struct WindowsClipboard;

/// Closes the clipboard when an opened scope ends, including early returns.
struct OpenScope;

impl OpenScope {
    fn open() -> Option<Self> {
        // SAFETY: a null owner associates the clipboard with this task.
        (unsafe { OpenClipboard(std::ptr::null_mut()) } != 0).then_some(Self)
    }
}

impl Drop for OpenScope {
    fn drop(&mut self) {
        // SAFETY: this scope opened the clipboard successfully.
        unsafe { CloseClipboard() };
    }
}

impl WindowsClipboard {
    pub(crate) fn load(&self) -> Result<String, String> {
        // SAFETY: querying format availability has no preconditions.
        if unsafe { IsClipboardFormatAvailable(u32::from(CF_UNICODETEXT)) } == 0 {
            return Err("the clipboard holds no Unicode text".into());
        }
        let _scope = OpenScope::open().ok_or("the clipboard is in use")?;
        // SAFETY: the clipboard is open; the returned handle stays owned by it.
        let handle: HANDLE = unsafe { GetClipboardData(u32::from(CF_UNICODETEXT)) };
        if handle.is_null() {
            return Err("the clipboard text could not be read".into());
        }
        // SAFETY: CF_UNICODETEXT data is a movable global memory object.
        let data = unsafe { GlobalLock(handle as HGLOBAL) } as *const u16;
        if data.is_null() {
            return Err("the clipboard text could not be locked".into());
        }
        let mut length = 0;
        // SAFETY: CF_UNICODETEXT is NUL-terminated UTF-16 within the locked object.
        while unsafe { *data.add(length) } != 0 {
            length += 1;
        }
        let text = String::from_utf16_lossy(unsafe { std::slice::from_raw_parts(data, length) });
        // SAFETY: balances the GlobalLock above.
        unsafe { GlobalUnlock(handle as HGLOBAL) };
        Ok(text)
    }

    pub(crate) fn store(&self, text: String) {
        self.store_content(&ClipboardContent::from_text(text));
    }

    /// The text and the HTML, read in one go so that they belong together.
    pub(crate) fn load_content(&self) -> Result<ClipboardContent, String> {
        let _scope = OpenScope::open().ok_or("the clipboard is in use")?;
        let html = html_format()
            .and_then(global_bytes)
            .and_then(|data| decode_windows_html(&data))
            .map(|html| html.markup);
        let text = global_bytes(u32::from(CF_UNICODETEXT)).map(|data| {
            let units: Vec<u16> = data
                .chunks_exact(2)
                .map(|unit| u16::from_le_bytes([unit[0], unit[1]]))
                .take_while(|unit| *unit != 0)
                .collect();
            String::from_utf16_lossy(&units)
        });
        Ok(ClipboardContent { text, html })
    }

    /// Replace everything on the clipboard with this content.
    pub(crate) fn store_content(&self, content: &ClipboardContent) {
        let Some(_scope) = OpenScope::open() else {
            return;
        };
        // SAFETY: the clipboard is open and owned by this task.
        unsafe { EmptyClipboard() };
        if let Some(text) = &content.text {
            let data: Vec<u8> = text
                .encode_utf16()
                .chain(std::iter::once(0))
                .flat_map(u16::to_le_bytes)
                .collect();
            set_global_bytes(u32::from(CF_UNICODETEXT), &data);
        }
        if let Some((format, html)) = html_format().zip(content.html.as_ref()) {
            let mut data = encode_windows_html(html, None);
            // Programs read the data as a C string.
            data.push(0);
            set_global_bytes(format, &data);
        }
    }
}

/// The number this session gives the HTML format.
fn html_format() -> Option<u32> {
    let name: Vec<u16> = WINDOWS_HTML_FORMAT
        .encode_utf16()
        .chain(std::iter::once(0))
        .collect();
    // SAFETY: `name` is a NUL-terminated string that outlives the call.
    let format = unsafe { RegisterClipboardFormatW(name.as_ptr()) };
    (format != 0).then_some(format)
}

/// A copy of the open clipboard's data in `format`.
fn global_bytes(format: u32) -> Option<Vec<u8>> {
    // SAFETY: the callers hold the clipboard open; the handle stays owned by it.
    let handle = unsafe { GetClipboardData(format) } as HGLOBAL;
    if handle.is_null() {
        return None;
    }
    // SAFETY: both formats are movable global memory objects.
    let (size, data) = unsafe { (GlobalSize(handle), GlobalLock(handle) as *const u8) };
    if data.is_null() {
        return None;
    }
    // SAFETY: the locked object is `size` bytes long.
    let bytes = unsafe { std::slice::from_raw_parts(data, size) }.to_vec();
    // SAFETY: balances the GlobalLock above.
    unsafe { GlobalUnlock(handle) };
    Some(bytes)
}

/// Give the open clipboard `data` in `format`.
fn set_global_bytes(format: u32, data: &[u8]) {
    // SAFETY: allocates a movable object that the clipboard may own.
    let memory = unsafe { GlobalAlloc(GMEM_MOVEABLE, data.len()) };
    if memory.is_null() {
        return;
    }
    // SAFETY: `memory` is a fresh movable object of `data.len()` bytes.
    let target = unsafe { GlobalLock(memory) } as *mut u8;
    if target.is_null() {
        // SAFETY: the clipboard does not own the object yet.
        unsafe { GlobalFree(memory) };
        return;
    }
    // SAFETY: both buffers hold `data.len()` bytes and do not overlap.
    unsafe {
        std::ptr::copy_nonoverlapping(data.as_ptr(), target, data.len());
        GlobalUnlock(memory);
    }
    // SAFETY: on success the clipboard owns `memory`; otherwise free it.
    if unsafe { SetClipboardData(format, memory as HANDLE) }.is_null() {
        unsafe { GlobalFree(memory) };
    }
}

#[cfg(test)]
mod tests {
    use super::WindowsClipboard;

    #[test]
    fn unicode_text_round_trips_and_the_previous_text_is_restored() {
        let clipboard = WindowsClipboard;
        let previous = clipboard.load().ok();
        let text = "Div ✓ 日本語 \u{1F600}".to_string();
        clipboard.store(text.clone());
        let loaded = clipboard.load();
        if let Some(previous) = previous {
            clipboard.store(previous);
        }
        assert_eq!(loaded, Ok(text));
    }
}
