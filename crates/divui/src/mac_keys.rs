//! The keys of text on macOS.
//!
//! Command does there what Control does on Windows and Linux, Option moves by
//! words and paragraphs, and Command to the ends of a line and of the text.
//! Control with a letter edits too. Apple lists these keys under "Document
//! shortcuts" in its guide "Mac keyboard shortcuts" (support.apple.com/102650).
//! Command with Delete is the system's `deleteToBeginningOfLine:`. No recording
//! of Chrome on macOS confirms them yet.
//!
//! A window on macOS uses them. A document without a window has the same keys
//! on every system.

use div_engine::{CaretMove, HostMove, NodeHandle, TextDirection};

use crate::document::Document;
use crate::{EditCommand, Error, InputType, Modifiers, TextUnit};

/// What a key press in text means.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum MacKey {
    /// The same as on the other systems.
    Same,
    /// What this key does on the other systems.
    Like(i32, &'static str, Modifiers),
    /// Delete up to the edge of the line, or the selection.
    DeleteLine(TextDirection),
    /// Move to the start or the end of the paragraph.
    Paragraph(TextDirection),
    /// It leaves the caret alone and scrolls.
    Scroll,
}

/// The meaning of a press where the line runs from right to left (`rtl`) or
/// from left to right.
pub(crate) fn meaning(key_code: i32, key: &str, modifiers: Modifiers, rtl: bool) -> MacKey {
    const HOME: (i32, &str) = (36, "Home");
    const END: (i32, &str) = (35, "End");
    const LEFT: (i32, &str) = (37, "ArrowLeft");
    const RIGHT: (i32, &str) = (39, "ArrowRight");
    let is = |(code, name): (i32, &str)| key_code == code || key.eq_ignore_ascii_case(name);
    let shift = Modifiers(modifiers.0 & Modifiers::SHIFT.0);
    let like =
        |(code, name): (i32, &'static str), more: Modifiers| MacKey::Like(code, name, shift | more);
    let (control, none) = (Modifiers::CTRL, Modifiers::NONE);
    match modifiers.without(Modifiers::SHIFT) {
        Modifiers::ALT if is((38, "ArrowUp")) => MacKey::Paragraph(TextDirection::Backward),
        Modifiers::ALT if is((40, "ArrowDown")) => MacKey::Paragraph(TextDirection::Forward),
        Modifiers::ALT => [LEFT, RIGHT, (8, "Backspace"), (46, "Delete")]
            .into_iter()
            .find(|name| is(*name))
            .map_or(MacKey::Same, |name| like(name, control)),
        Modifiers::META => {
            if is(LEFT) {
                like(if rtl { END } else { HOME }, none)
            } else if is(RIGHT) {
                like(if rtl { HOME } else { END }, none)
            } else if is((38, "ArrowUp")) {
                like(HOME, control)
            } else if is((40, "ArrowDown")) {
                like(END, control)
            } else if is((8, "Backspace")) {
                MacKey::DeleteLine(TextDirection::Backward)
            } else {
                MacKey::Same
            }
        }
        Modifiers::CTRL => match key.to_ascii_lowercase().as_str() {
            "a" => like(HOME, none),
            "e" => like(END, none),
            "f" => like(if rtl { LEFT } else { RIGHT }, none),
            "b" => like(if rtl { RIGHT } else { LEFT }, none),
            "p" => like((38, "ArrowUp"), none),
            "n" => like((40, "ArrowDown"), none),
            "h" => MacKey::Like(8, "Backspace", none),
            "d" => MacKey::Like(46, "Delete", none),
            "k" => MacKey::DeleteLine(TextDirection::Forward),
            _ => MacKey::Same,
        },
        Modifiers::NONE if shift == none => {
            let scrolls = [HOME, END, (33, "PageUp"), (34, "PageDown")];
            if scrolls.into_iter().any(is) {
                MacKey::Scroll
            } else {
                MacKey::Same
            }
        }
        _ => MacKey::Same,
    }
}

impl Document {
    /// Use the keys of macOS from now on.
    #[cfg(any(test, all(feature = "macos", target_os = "macos")))]
    pub(crate) fn use_mac_keys(&self) {
        self.inner.mac_keys.set(true);
    }

    /// Whether `modifiers` make a letter a shortcut such as copy: Command
    /// alone with the keys of macOS.
    pub(crate) fn is_shortcut(&self, modifiers: Modifiers) -> bool {
        let control = modifiers.contains(Modifiers::CTRL);
        let command = modifiers.contains(Modifiers::META);
        if self.inner.mac_keys.get() {
            command && !control
        } else {
            command || control
        }
    }

    /// Whether a click in a list of several choices adds to them, and A
    /// chooses them all: with Control, or Command with the keys of macOS,
    /// where a click with Control is one of the right button.
    pub(crate) fn adds_to_choice(&self, modifiers: Modifiers) -> bool {
        modifiers.contains(if self.inner.mac_keys.get() {
            Modifiers::META
        } else {
            Modifiers::CTRL
        })
    }

    /// What a press means for the text with the caret or the selection, with
    /// the keys of macOS.
    pub(crate) fn mac_key(
        &self,
        target: NodeHandle,
        key_code: i32,
        key: &str,
        modifiers: Modifiers,
    ) -> Result<MacKey, Error> {
        if !self.inner.mac_keys.get() {
            return Ok(MacKey::Same);
        }
        let host = self.focused_editing_host()?;
        if host.is_none()
            && self.focused_text_control()?.is_none()
            && (!modifiers.contains(Modifiers::SHIFT)
                || self
                    .with_engine(div_engine::Engine::page_selection)?
                    .is_none())
        {
            return Ok(MacKey::Same);
        }
        let rtl = self.with_engine(|engine| {
            engine
                .computed_style(host.unwrap_or(target))
                .map(|style| style.direction == div_style::Direction::Rtl)
        })??;
        Ok(meaning(key_code, key, modifiers, rtl))
    }

    /// Move the caret of the focused field or host to the edge of its
    /// paragraph, or with `extend` the end of the selection. Whether there is
    /// such a caret.
    pub(crate) fn move_by_paragraph(
        &self,
        target: NodeHandle,
        direction: TextDirection,
        extend: bool,
    ) -> Result<bool, Error> {
        let forward = direction == TextDirection::Forward;
        if let Some(host) = self.focused_editing_host()? {
            let to = HostMove::ParagraphEdge;
            return self.move_in_host(host, to, forward, extend).map(|_| true);
        }
        if self.focused_text_control()? != Some(target) || !self.is_editable_target(target)? {
            return Ok(false);
        }
        let step = if forward {
            CaretMove::ParagraphEnd
        } else {
            CaretMove::ParagraphStart
        };
        self.move_in_control(target, step, extend).map(|_| true)
    }

    /// Delete from the caret to the edge of its line.
    pub(crate) fn delete_line(&self, direction: TextDirection) -> Result<(), Error> {
        let Some(host) = self.focused_editing_host()? else {
            let unit = TextUnit::Line;
            return self.edit_focused(EditCommand::Delete { direction, unit });
        };
        let input_type = match direction {
            TextDirection::Backward => InputType::DeleteSoftLineBackward,
            TextDirection::Forward => InputType::DeleteSoftLineForward,
        };
        self.edit_host(host, input_type, None, |engine| {
            engine.delete_line_in_editing_host(host, direction)
        })
    }
}

#[cfg(test)]
#[path = "mac_keys_tests.rs"]
mod tests;
