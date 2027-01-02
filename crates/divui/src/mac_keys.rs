//! The keys of text on macOS.
//!
//! Command does there what Control does on Windows and Linux, Option moves by
//! words and paragraphs, and Command to the ends of a line and of the text.
//! Control with a letter edits too. The system has a list of these keys and of
//! what each means (`StandardKeyBinding.dict`).
//! `tests/fidelity/fixtures/mac-keys-v1` records what Chrome 147 does for each,
//! and `mac_keys_oracle.rs` compares.
//!
//! A click of the left button with Control is here too.
//!
//! A window on macOS uses them. A document without a window has the same keys
//! on every system.

use std::cell::RefCell;
use std::rc::Rc;

use div_dom::FormControlRole;
use div_engine::{
    CaretMove, Engine, EngineError, HostMove, NodeHandle, TextDirection, TextEdit, TextEntry,
};

use crate::document::Document;
use crate::{
    Buttons, EditCommand, Error, InputType, Modifiers, MouseButton, PointerInput, PointerInputKind,
    PointerType, TextUnit,
};

/// What a key press in text means.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum MacKey {
    /// The same as on the other systems.
    Same,
    /// What this key does on the other systems.
    Like(i32, &'static str, Modifiers),
    /// What no key does there.
    Do(MacAction),
    /// It leaves the caret alone and scrolls.
    Scroll,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum MacAction {
    /// Move to the start or the end of the paragraph, or extend the selection
    /// there.
    ParagraphEdge { forward: bool, extend: bool },
    /// The same after a step of one character, which leaves a paragraph whose
    /// edge the caret is at.
    NextParagraphEdge { forward: bool },
    /// Delete the selection or up to the edge of the word, the line or, only
    /// forward, the paragraph. Control-Y puts the text back.
    Cut { forward: bool, unit: CutUnit },
    /// A line break after the caret.
    OpenLine,
    /// Exchange the characters around the caret.
    Transpose,
    /// Insert what [`Self::Cut`] deleted.
    Yank,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum CutUnit {
    Word,
    Line,
    Paragraph,
}

/// The text for Control-Y, one for all windows.
#[derive(Default)]
struct Cut {
    text: String,
    /// The document and its caret right after the deletion. Another deletion
    /// from there adds to the text.
    place: Option<(usize, u64)>,
}

thread_local! {
    static CUT: RefCell<Cut> = RefCell::default();
}

/// What a deletion took out of `before`, where the caret now is in `after`.
fn deleted(before: &str, (after, caret): (&str, usize)) -> Option<String> {
    // A space at the edge of a line becomes a no-break space.
    let [before, start, end] =
        [before, &after[..caret], &after[caret..]].map(|text| text.replace('\u{a0}', " "));
    let rest = before.strip_prefix(&start)?;
    let text = rest.strip_suffix(&end)?;
    (!text.is_empty()).then(|| text.to_owned())
}

/// The meaning of a press where the line runs from right to left (`rtl`) or
/// from left to right.
pub(crate) fn meaning(key_code: i32, key: &str, modifiers: Modifiers, rtl: bool) -> MacKey {
    const HOME: (i32, &str) = (36, "Home");
    const END: (i32, &str) = (35, "End");
    const PAGE_UP: (i32, &str) = (33, "PageUp");
    const PAGE_DOWN: (i32, &str) = (34, "PageDown");
    const LEFT: (i32, &str) = (37, "ArrowLeft");
    const UP: (i32, &str) = (38, "ArrowUp");
    const RIGHT: (i32, &str) = (39, "ArrowRight");
    const DOWN: (i32, &str) = (40, "ArrowDown");
    const BACKSPACE: (i32, &str) = (8, "Backspace");
    const DELETE: (i32, &str) = (46, "Delete");
    let pressed = [
        HOME, END, PAGE_UP, PAGE_DOWN, LEFT, UP, RIGHT, DOWN, BACKSPACE, DELETE,
    ]
    .into_iter()
    .find(|(code, name)| key_code == *code || key.eq_ignore_ascii_case(name));
    let extend = modifiers.contains(Modifiers::SHIFT);
    let shift = Modifiers(modifiers.0 & Modifiers::SHIFT.0);
    let (control, none) = (Modifiers::CTRL, Modifiers::NONE);
    let like =
        |(code, name): (i32, &'static str), more: Modifiers| MacKey::Like(code, name, shift | more);
    let cut = |forward, unit| MacKey::Do(MacAction::Cut { forward, unit });
    let edge = |forward| MacKey::Do(MacAction::ParagraphEdge { forward, extend });
    let line = |to_left: bool| like(if to_left != rtl { HOME } else { END }, none);
    // Before and after the caret, in the direction of the line.
    let (before, after) = if rtl { (RIGHT, LEFT) } else { (LEFT, RIGHT) };
    let option_control = Modifiers::ALT | control;
    let letter = key.to_ascii_lowercase();
    match (modifiers.without(Modifiers::SHIFT), pressed) {
        (Modifiers::ALT, Some(UP | DOWN)) if !extend => MacKey::Do(MacAction::NextParagraphEdge {
            forward: pressed == Some(DOWN),
        }),
        (Modifiers::ALT, Some(BACKSPACE)) if !extend => cut(false, CutUnit::Word),
        (Modifiers::ALT, Some(DELETE)) if !extend => cut(true, CutUnit::Word),
        (Modifiers::ALT, Some(key @ (LEFT | RIGHT | UP | DOWN))) => like(key, control),
        (Modifiers::ALT, Some(key @ (PAGE_UP | PAGE_DOWN))) => like(key, none),
        (Modifiers::META | Modifiers::CTRL, Some(key @ (LEFT | RIGHT))) => line(key == LEFT),
        (Modifiers::META, Some(UP)) => like(HOME, control),
        (Modifiers::META, Some(DOWN)) => like(END, control),
        (Modifiers::META, Some(BACKSPACE)) if !extend => cut(false, CutUnit::Line),
        (Modifiers::CTRL, Some(BACKSPACE)) if !extend => like(BACKSPACE, none),
        (Modifiers::CTRL, None) => match (letter.as_str(), extend) {
            ("a", _) => edge(false),
            ("e", _) => edge(true),
            ("b", _) => like(before, none),
            ("f", _) => like(after, none),
            ("p", _) => like(UP, none),
            ("n", _) => like(DOWN, none),
            ("h", false) => like(BACKSPACE, none),
            ("d", false) => like(DELETE, none),
            ("k", false) => cut(true, CutUnit::Paragraph),
            ("o", false) => MacKey::Do(MacAction::OpenLine),
            ("t", false) => MacKey::Do(MacAction::Transpose),
            ("y", false) => MacKey::Do(MacAction::Yank),
            _ => MacKey::Same,
        },
        (held, Some(BACKSPACE)) if held == option_control && !extend => cut(false, CutUnit::Word),
        (held, None) if held == option_control => match letter.as_str() {
            "b" => like(before, control),
            "f" => like(after, control),
            _ => MacKey::Same,
        },
        (Modifiers::NONE, Some(key @ (HOME | END))) if extend => like(key, control),
        (Modifiers::NONE, Some(HOME | END | PAGE_UP | PAGE_DOWN)) if !extend => MacKey::Scroll,
        _ => MacKey::Same,
    }
}

impl Document {
    /// Use the keys of macOS from now on.
    #[cfg(any(test, all(feature = "macos", target_os = "macos")))]
    pub(crate) fn use_mac_keys(&self) -> Result<(), Error> {
        self.inner.mac_keys.set(true);
        self.with_engine_mut(|engine| {
            engine.set_mac_editing(true);
            Ok(())
        })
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

    /// A press of the left button with Control opens a menu on macOS, as one of
    /// the right button does. Such a press and its release are handled as that
    /// button's, and their events tell of the left one
    /// ([`Self::told_buttons`]).
    pub(crate) fn control_click(&self, input: PointerInput) -> PointerInput {
        let control_click = &self.inner.control_click;
        let left = input.pointer_type == PointerType::Mouse && input.button == MouseButton::Main;
        if input.kind == PointerInputKind::Down {
            let control = input.modifiers.contains(Modifiers::CTRL);
            control_click.set(self.inner.mac_keys.get() && left && control);
        }
        let ends = matches!(input.kind, PointerInputKind::Down | PointerInputKind::Up);
        if left && ends && control_click.get() {
            return PointerInput {
                button: MouseButton::Secondary,
                ..input
            };
        }
        input
    }

    /// The button and the held buttons that an event names.
    pub(crate) fn told_buttons(
        &self,
        button: Option<MouseButton>,
        buttons: Buttons,
    ) -> (Option<MouseButton>, Buttons) {
        if !self.inner.control_click.get() {
            return (button, buttons);
        }
        let held = if buttons.contains(Buttons::SECONDARY) {
            buttons.without(Buttons::SECONDARY).with(Buttons::PRIMARY)
        } else {
            buttons
        };
        let button = button.map(|button| match button {
            MouseButton::Secondary => MouseButton::Main,
            other => other,
        });
        (button, held)
    }

    /// Whether an arrow up or down goes to an end of the page with these held,
    /// where no text takes it: Command alone with the keys of macOS.
    pub(crate) fn scrolls_to_an_end(&self, modifiers: Modifiers) -> bool {
        self.inner.mac_keys.get() && modifiers == Modifiers::META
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
                || self.with_engine(Engine::page_selection)?.is_none())
        {
            return Ok(MacKey::Same);
        }
        let rtl = self.runs_to_the_left(host.unwrap_or(target))?;
        Ok(meaning(key_code, key, modifiers, rtl))
    }

    /// Do in the focused field or editing host what only macOS has a key for.
    /// Whether there is such a caret.
    pub(crate) fn do_mac_action(
        &self,
        target: NodeHandle,
        action: MacAction,
    ) -> Result<bool, Error> {
        let host = self.focused_editing_host()?;
        if host.is_none()
            && (self.focused_text_control()? != Some(target) || !self.is_editable_target(target)?)
        {
            return Ok(false);
        }
        match action {
            MacAction::ParagraphEdge { forward, extend } => {
                self.move_to_paragraph_edge(target, host, forward, (extend, false))?;
            }
            MacAction::NextParagraphEdge { forward } => {
                self.move_to_paragraph_edge(target, host, forward, (false, true))?;
            }
            MacAction::Cut { forward, unit } => self.cut_text_away(host, forward, unit)?,
            MacAction::OpenLine => self.open_line(target, host)?,
            MacAction::Transpose => match host {
                Some(host) => {
                    self.edit_host(host, InputType::InsertTranspose, None, |engine| {
                        engine.transpose_in_editing_host(host)
                    })?;
                }
                None => self.edit_text_as(target, InputType::InsertTranspose, |engine| {
                    engine.transpose_text(target)
                })?,
            },
            MacAction::Yank => self.yank(target, host)?,
        }
        Ok(true)
    }

    /// Move a caret to the edge of its paragraph, first `past` one character.
    fn move_to_paragraph_edge(
        &self,
        target: NodeHandle,
        host: Option<NodeHandle>,
        forward: bool,
        (extend, past): (bool, bool),
    ) -> Result<(), Error> {
        if let Some(host) = host {
            if past {
                self.step_in_host(host, forward)?;
            }
            self.move_in_host(host, HostMove::ParagraphEdge, forward, extend)?;
            return Ok(());
        }
        let (direction, edge) = if forward {
            (TextDirection::Forward, CaretMove::ParagraphEnd)
        } else {
            (TextDirection::Backward, CaretMove::ParagraphStart)
        };
        self.mutate_control(target, true, |engine| {
            if past {
                let step = EditCommand::Move {
                    direction,
                    unit: TextUnit::Grapheme,
                    extend: false,
                };
                engine.edit_text(target, step)?;
            }
            engine.move_caret(target, edge, extend)
        })?;
        self.with_engine_mut(|engine| engine.reveal_caret_in_page(target))
    }

    /// Move a host's caret over one character, before or after it in the text.
    fn step_in_host(&self, host: NodeHandle, forward: bool) -> Result<(), Error> {
        let rtl = self.runs_to_the_left(host)?;
        self.move_in_host(host, HostMove::Character, forward != rtl, false)?;
        Ok(())
    }

    fn runs_to_the_left(&self, element: NodeHandle) -> Result<bool, Error> {
        let direction = self
            .with_engine(|engine| engine.computed_style(element).map(|style| style.direction))??;
        Ok(direction == div_style::Direction::Rtl)
    }

    /// An edit of a text control with its two events.
    fn edit_text_as(
        &self,
        target: NodeHandle,
        input_type: InputType,
        edit: impl FnOnce(&mut Engine) -> Result<TextEdit, EngineError>,
    ) -> Result<(), Error> {
        if self.editing_target()? != Some(target)
            || !self.before_edit(target, input_type, None, false)?
        {
            return Ok(());
        }
        if self.mutate_control(target, true, edit)?.edited {
            self.after_edit(target, input_type, None, false)?;
        }
        Ok(())
    }

    /// The text with the caret and where the caret or the selection starts in
    /// it. `None` for a password, which Control-Y must not show elsewhere.
    fn text_and_caret(&self, host: Option<NodeHandle>) -> Result<Option<(String, usize)>, Error> {
        if let Some(host) = host {
            return self.with_engine_mut(|engine| engine.editing_host_text(host));
        }
        let Some(target) = self.editing_target()? else {
            return Ok(None);
        };
        Ok(self.with_engine(|engine| {
            engine.control_state(target).map(|control| {
                control
                    .filter(|control| !control.password)
                    .map(|control| (control.value.clone(), control.selection().0))
            })
        })??)
    }

    /// Delete the selection, or up to an edge, and keep the text for Control-Y.
    /// A deletion right after another one adds to its text.
    fn cut_text_away(
        &self,
        host: Option<NodeHandle>,
        forward: bool,
        unit: CutUnit,
    ) -> Result<(), Error> {
        let document = Rc::as_ptr(&self.inner) as usize;
        let place = || -> Result<_, Error> {
            let caret = self.with_engine(Engine::caret_generation)?;
            Ok(caret.map(|caret| (document, caret)))
        };
        let (start, before) = (place()?, self.text_and_caret(host)?);
        self.delete_up_to(host, forward, unit)?;
        let text = match (&before, self.text_and_caret(host)?) {
            (Some((before, _)), Some((after, caret))) => deleted(before, (&after, caret)),
            _ => None,
        };
        let Some(text) = text else {
            return Ok(());
        };
        let end = place()?;
        CUT.with_borrow_mut(|cut| {
            if start.is_none() || cut.place != start {
                cut.text.clear();
            }
            // Chrome adds to the end, also what was deleted backward.
            cut.text.push_str(&text);
            cut.place = end;
        });
        Ok(())
    }

    /// Delete the selection, or from the caret to an edge.
    fn delete_up_to(
        &self,
        host: Option<NodeHandle>,
        forward: bool,
        unit: CutUnit,
    ) -> Result<(), Error> {
        let (direction, character) = if forward {
            (TextDirection::Forward, InputType::DeleteContentForward)
        } else {
            (TextDirection::Backward, InputType::DeleteContentBackward)
        };
        let input_type = match (unit, forward) {
            _ if self.has_selected_text(host)? => character,
            (CutUnit::Word, false) => InputType::DeleteWordBackward,
            (CutUnit::Word, true) => InputType::DeleteWordForward,
            (CutUnit::Line, false) => InputType::DeleteSoftLineBackward,
            (CutUnit::Line, true) => InputType::DeleteSoftLineForward,
            (CutUnit::Paragraph, _) => InputType::DeleteHardLineForward,
        };
        if let Some(host) = host {
            return self.edit_host(host, input_type, None, |engine| match unit {
                CutUnit::Word => engine.delete_in_editing_host(host, direction, TextUnit::Word),
                CutUnit::Line => engine.delete_line_in_editing_host(host, direction),
                CutUnit::Paragraph => engine.delete_to_paragraph_end_in_editing_host(host),
            });
        }
        let Some(target) = self.editing_target()? else {
            return Ok(());
        };
        let unit = match unit {
            CutUnit::Word => TextUnit::Word,
            CutUnit::Line => TextUnit::Line,
            CutUnit::Paragraph => {
                return self.edit_text_as(target, input_type, |engine| {
                    engine.delete_to_paragraph_end(target)
                });
            }
        };
        self.edit_text_as(target, input_type, |engine| {
            engine.edit_text_with_result(target, EditCommand::Delete { direction, unit })
        })
    }

    fn has_selected_text(&self, host: Option<NodeHandle>) -> Result<bool, Error> {
        if host.is_some() {
            return Ok(self
                .with_engine(Engine::page_selection)?
                .is_some_and(|selection| !selection.is_collapsed()));
        }
        Ok(match self.editing_target()? {
            Some(target) => self.selected_text(target)?.is_some(),
            None => false,
        })
    }

    /// Break the line after the caret. A field of one line has no breaks: the
    /// caret only goes back by one there.
    fn open_line(&self, target: NodeHandle, host: Option<NodeHandle>) -> Result<(), Error> {
        let Some(host) = host else {
            if self.takes_line_breaks(target)? {
                let before = self.text_and_caret(None)?;
                self.enter_line_break()?;
                if self.text_and_caret(None)? == before {
                    return Ok(());
                }
            }
            return self.edit_focused(EditCommand::Move {
                direction: TextDirection::Backward,
                unit: TextUnit::Grapheme,
                extend: false,
            });
        };
        let before = self.text_and_caret(Some(host))?;
        let paragraph = self.breaks_paragraphs(host)?;
        let input_type = if paragraph {
            InputType::InsertParagraph
        } else {
            InputType::InsertLineBreak
        };
        self.edit_host(host, input_type, None, |engine| {
            engine.break_in_editing_host(host, paragraph)
        })?;
        if self.text_and_caret(Some(host))? != before {
            self.step_in_host(host, false)?;
        }
        Ok(())
    }

    fn takes_line_breaks(&self, control: NodeHandle) -> Result<bool, Error> {
        Ok(self.with_engine(|engine| {
            engine
                .control_state(control)
                .map(|state| state.map(|state| state.role))
        })?? == Some(FormControlRole::TextArea))
    }

    fn breaks_paragraphs(&self, host: NodeHandle) -> Result<bool, Error> {
        Ok(!self.with_engine(|engine| engine.editing_host_is_plaintext(host))??)
    }

    /// Insert the text that was cut, line by line where there are lines.
    fn yank(&self, target: NodeHandle, host: Option<NodeHandle>) -> Result<(), Error> {
        let text = CUT.with_borrow(|cut| cut.text.clone());
        if text.is_empty() {
            return Ok(());
        }
        let input_type = InputType::InsertFromYank;
        if host.is_none() && !self.takes_line_breaks(target)? {
            return self.enter_text_as(&text, TextEntry::Pasted, input_type);
        }
        for (index, line) in text.split('\n').enumerate() {
            if index > 0 {
                match host {
                    Some(host) => {
                        let paragraph = self.breaks_paragraphs(host)?;
                        self.edit_host(host, input_type, None, |engine| {
                            engine.break_in_editing_host(host, paragraph)
                        })?;
                    }
                    None => self.enter_text_as("\n", TextEntry::LineBreak, input_type)?,
                }
            }
            if line.is_empty() {
                continue;
            }
            match host {
                Some(host) => self.edit_host(host, input_type, Some(line), |engine| {
                    engine.type_in_editing_host(host, line)
                })?,
                None => self.enter_text_as(line, TextEntry::Pasted, input_type)?,
            }
        }
        Ok(())
    }
}

#[cfg(all(test, target_os = "macos"))]
#[path = "mac_keys_oracle.rs"]
mod oracle;
#[cfg(test)]
#[path = "mac_keys_tests.rs"]
mod tests;
