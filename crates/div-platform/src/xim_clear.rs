//! Winit precedes a commit with a synthetic empty preedit. Wait until
//! the end of the event batch to distinguish it from an actual cancellation.
use super::{Ime, ImeState};
use crate::PlatformApplication;

impl ImeState {
    pub(super) fn defer_xim_clear(&mut self, event: &Ime) -> bool {
        self.pending_clear =
            self.composing && matches!(event, Ime::Preedit(text, _) if text.is_empty());
        self.pending_clear
    }

    pub(super) fn finish_clear(&mut self, app: &mut dyn PlatformApplication) -> bool {
        std::mem::take(&mut self.pending_clear)
            && self.composing
            && self.deliver(Ime::Commit(String::new()), app)
    }
}

#[cfg(any(target_os = "linux", target_os = "windows"))]
impl super::WindowState {
    pub(super) fn finish_xim_clear(&mut self) {
        if self.ime.finish_clear(self.application.as_mut()) {
            self.request_redraw();
        }
    }
}
