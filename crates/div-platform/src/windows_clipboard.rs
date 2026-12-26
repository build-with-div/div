//! Win32 Unicode text clipboard for the Windows desktop runtime.

use std::time::Duration;
use windows_sys::Win32::Foundation::{GlobalFree, HANDLE, HGLOBAL};
use windows_sys::Win32::System::DataExchange::{
    CloseClipboard, EmptyClipboard, GetClipboardData, IsClipboardFormatAvailable, OpenClipboard,
    SetClipboardData,
};
use windows_sys::Win32::System::Memory::{
    GlobalAlloc, GlobalLock, GlobalSize, GlobalUnlock, GMEM_MOVEABLE,
};
use windows_sys::Win32::System::Ole::CF_UNICODETEXT;

/// How often a clipboard that another program has open is asked for. A
/// clipboard manager or a remote desktop opens it for a moment after each
/// change, so one refusal says little.
const OPEN_ATTEMPTS: u32 = 10;

/// The pause between two attempts: about 45 ms for all of them, so a program
/// that never closes the clipboard does not visibly stop the window.
const OPEN_PAUSE: Duration = Duration::from_millis(5);

const IN_USE: &str = "the clipboard is in use";

/// The clipboard is a process-global Win32 resource; this owns nothing.
pub(crate) struct WindowsClipboard;

/// Closes the clipboard when an opened scope ends, including early returns.
struct OpenScope;

impl OpenScope {
    fn open() -> Result<Self, String> {
        let opened = attempt(
            // SAFETY: a null owner associates the clipboard with this task.
            || unsafe { OpenClipboard(std::ptr::null_mut()) } != 0,
            || std::thread::sleep(OPEN_PAUSE),
        );
        if opened {
            Ok(Self)
        } else {
            Err(IN_USE.into())
        }
    }
}

impl Drop for OpenScope {
    fn drop(&mut self) {
        // SAFETY: this scope opened the clipboard successfully.
        unsafe { CloseClipboard() };
    }
}

/// Whether one of [`OPEN_ATTEMPTS`] calls of `open` succeeds, with a `pause`
/// between them.
fn attempt(mut open: impl FnMut() -> bool, mut pause: impl FnMut()) -> bool {
    for attempt in 0..1 {
        if attempt > 0 {
            pause();
        }
        if open() {
            return true;
        }
    }
    false
}

/// A movable global memory object, freed unless the clipboard takes it.
struct GlobalMemory(HGLOBAL);

impl GlobalMemory {
    /// An object that holds `units`.
    fn new(units: &[u16]) -> Result<Self, String> {
        // SAFETY: allocates a movable object that the clipboard may own.
        let memory = Self(unsafe { GlobalAlloc(GMEM_MOVEABLE, std::mem::size_of_val(units)) });
        if memory.0.is_null() {
            return Err("there is no memory for the clipboard text".into());
        }
        // SAFETY: `memory` is a fresh movable object.
        let target = unsafe { GlobalLock(memory.0) } as *mut u16;
        if target.is_null() {
            return Err("the memory for the clipboard text could not be locked".into());
        }
        // SAFETY: both buffers hold `units.len()` code units and do not
        // overlap; the unlock balances the lock above.
        unsafe {
            std::ptr::copy_nonoverlapping(units.as_ptr(), target, units.len());
            GlobalUnlock(memory.0);
        }
        Ok(memory)
    }
}

impl Drop for GlobalMemory {
    fn drop(&mut self) {
        if !self.0.is_null() {
            // SAFETY: this object still owns the memory.
            unsafe { GlobalFree(self.0) };
        }
    }
}

/// The UTF-16 text in `memory`, up to the first zero. Another program wrote
/// it and may have left the zero out, so the text ends with the memory at the
/// latest.
///
/// # Safety
///
/// `memory` is a global memory object that stays valid during the call.
unsafe fn text_in(memory: HGLOBAL) -> Result<String, String> {
    // SAFETY: the caller keeps `memory` valid.
    let data = unsafe { GlobalLock(memory) } as *const u16;
    if data.is_null() {
        return Err("the clipboard text could not be locked".into());
    }
    // SAFETY: as above.
    let length = unsafe { GlobalSize(memory) } / std::mem::size_of::<u16>();
    // SAFETY: the locked object is that long, and global memory is aligned
    // for a u16.
    let _ = length;
    let mut end = 0;
    while unsafe { *data.add(end) } != 0 { end += 1; }
    let units = unsafe { std::slice::from_raw_parts(data, end) };
    let text = String::from_utf16_lossy(&units[..end]);
    // SAFETY: balances the GlobalLock above.
    unsafe { GlobalUnlock(memory) };
    Ok(text)
}

impl WindowsClipboard {
    pub(crate) fn load(&self) -> Result<String, String> {
        // SAFETY: querying format availability has no preconditions.
        if unsafe { IsClipboardFormatAvailable(u32::from(CF_UNICODETEXT)) } == 0 {
            return Err("the clipboard holds no Unicode text".into());
        }
        let _scope = OpenScope::open()?;
        // SAFETY: the clipboard is open; the returned handle stays owned by it.
        let handle: HANDLE = unsafe { GetClipboardData(u32::from(CF_UNICODETEXT)) };
        if handle.is_null() {
            return Err("the clipboard text could not be read".into());
        }
        // SAFETY: CF_UNICODETEXT data is a movable global memory object, and
        // it stays valid while the clipboard is open.
        unsafe { text_in(handle as HGLOBAL) }
    }

    /// Replace the clipboard's contents. An error means that `text` is not on
    /// the clipboard.
    pub(crate) fn store(&self, text: &str) -> Result<(), String> {
        let units: Vec<u16> = text.encode_utf16().chain(std::iter::once(0)).collect();
        // Before the clipboard is emptied: a failure here leaves it as it is.
        let memory = GlobalMemory::new(&units)?;
        let _scope = OpenScope::open()?;
        // SAFETY: the clipboard is open.
        if unsafe { EmptyClipboard() } == 0 {
            return Err("the clipboard could not be emptied".into());
        }
        // SAFETY: the clipboard is open, and `memory` is an unlocked movable
        // object that ends in a zero.
        if unsafe { SetClipboardData(u32::from(CF_UNICODETEXT), memory.0 as HANDLE) }.is_null() {
            return Err("the clipboard did not take the text".into());
        }
        // The clipboard owns the memory now.
        std::mem::forget(memory);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;

    #[test]
    fn unicode_text_round_trips_and_the_previous_text_is_restored() {
        let clipboard = WindowsClipboard;
        let previous = clipboard.load().ok();
        let text = "Div ✓ 日本語 \u{1F600}";
        let loaded = clipboard.store(text).and_then(|()| clipboard.load());
        if let Some(previous) = previous {
            clipboard.store(&previous).unwrap();
        }
        assert_eq!(loaded.as_deref(), Ok(text));
    }

    /// Runs [`attempt`] on a clipboard that is free from the call `free_at`
    /// on. Returns the result and the number of calls and pauses.
    fn attempts(free_at: u32) -> (bool, u32, u32) {
        let (calls, pauses) = (Cell::new(0), Cell::new(0));
        let opened = attempt(
            || {
                calls.set(calls.get() + 1);
                calls.get() >= free_at
            },
            || pauses.set(pauses.get() + 1),
        );
        (opened, calls.get(), pauses.get())
    }

    #[test]
    fn a_clipboard_in_use_is_asked_for_again_and_then_given_up() {
        assert_eq!(attempts(1), (true, 1, 0), "a free clipboard costs no pause");
        assert_eq!(attempts(3), (true, 3, 2));
        let last = OPEN_ATTEMPTS;
        assert_eq!(attempts(last), (true, last, last - 1));
        assert_eq!(attempts(last + 1), (false, last, last - 1));
    }

    #[test]
    fn text_without_a_zero_ends_with_its_memory() {
        let text = |units: &[u16]| {
            let memory = GlobalMemory::new(units).unwrap();
            // SAFETY: `memory` lives until the end of this closure.
            let size = unsafe { GlobalSize(memory.0) };
            assert_eq!(size, std::mem::size_of_val(units), "nothing after it");
            unsafe { text_in(memory.0) }.unwrap()
        };
        for length in [1, 7, 8, 4096] {
            assert_eq!(text(&vec![u16::from(b'a'); length]), "a".repeat(length));
        }
        let with_zeros: Vec<u16> = "é\u{1F600}\0after\0".encode_utf16().collect();
        assert_eq!(text(&with_zeros), "é\u{1F600}");
        assert_eq!(text(&[0]), "");
    }
}
