//! Middle presses in the supplementary scroll-bar-v1 recordings.

use super::{Engine, EngineError, Held, Hold, ScrollBarInput, ScrollBarPart};

const MIDDLE: u16 = 4;

impl Held {
    pub(super) fn middle_drag(&self) -> bool {
        cfg!(target_os = "linux") && self.button == MIDDLE
    }

    /// Windows does not step on press. At native scale a middle drag
    /// on the thumb pans continuously, even away from the bar. The
    /// zoomed capture shows no movement for the same drag.
    pub(super) fn start_middle_pan(&mut self, part: ScrollBarPart, zoom: f64) {
        if cfg!(windows) && self.button == MIDDLE && part == ScrollBarPart::Thumb && zoom == 1.0 {
            self.hold = Hold::Pan {
                origin: self.pointer,
                moving: false,
            };
        }
    }

    pub(super) fn release_input(&self) -> ScrollBarInput {
        if self.button == MIDDLE && !self.moved && !matches!(self.hold, Hold::Free) {
            ScrollBarInput::IdleMiddleRelease
        } else {
            ScrollBarInput::Released
        }
    }
}

impl Engine {
    /// The captures measure the settled offset. Use the pointer displacement
    /// per frame while held, stopping at a limit or at the original point.
    pub(super) fn sample_middle_pan(&mut self, mut held: Held) -> Result<(), EngineError> {
        let Hold::Pan {
            origin,
            moving: true,
        } = held.hold
        else {
            return Ok(());
        };
        if self.held_scroll_bar(&held).is_none() {
            held.hold = Hold::Free;
        } else {
            let before = self.device_scroll_offset(held.scroller)?;
            let dx = self.device_px(f64::from(held.pointer.0 - origin.0));
            let dy = self.device_px(f64::from(held.pointer.1 - origin.1));
            let (x, y) = self.clamp_scroll_offset(
                held.scroller,
                before.0 + dx.round(),
                before.1 + dy.round(),
            )?;
            let moving = self.move_scroller(held.scroller, x, y)?;
            held.moved |= moving;
            held.hold = Hold::Pan { origin, moving };
        }
        self.scroll_bars.held = Some(held);
        Ok(())
    }

    /// On an idle middle release Chrome keeps the active chain until the
    /// next pointer input. The button and pointer capture still end now.
    pub(crate) fn finish_bar_active_chain(&mut self, pointer_id: u64, input: ScrollBarInput) {
        if input == ScrollBarInput::IdleMiddleRelease {
            self.scroll_bars.idle_middle = Some(pointer_id);
        } else {
            self.active_chains.remove(&pointer_id);
        }
    }

    pub(crate) fn clear_idle_middle(&mut self, pointer_id: u64) {
        if self.scroll_bars.idle_middle == Some(pointer_id) {
            self.scroll_bars.idle_middle = None;
            self.active_chains.remove(&pointer_id);
            self.note_selector_state_change();
        }
    }
}
