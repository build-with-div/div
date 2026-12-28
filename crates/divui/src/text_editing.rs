//! Editing in the focused text control or HTML editing host: typing, deleting, undo, the
//! clipboard, input methods, caret keys and the mouse.
//!
//! The events, their order and data, and what each action leaves in the value
//! and on the clipboard are recorded from Chromium 147 in
//! `tests/fidelity/fixtures/text-entry-v1`; caret positions and scrolling in
//! `text-control-v1`.

use super::*;
use div_engine::{CaretMove, HostEditKind, TextEdit, TextEntry};

impl Document {
    /// Type `text` into the focused text control or editing host, as keys do.
    pub fn dispatch_text_input(&self, text: &str) -> Result<(), Error> {
        if let Some(host) = self.focused_editing_host()? {
            return self.type_in_editing_host(host, text);
        }
        self.enter_text(text, TextEntry::Typed)
    }

    pub(crate) fn focused_editing_host(&self) -> Result<Option<NodeHandle>, Error> {
        self.with_engine(|engine| match engine.focused() {
            Some(focused) => engine.editing_host_for_typing(focused),
            None => Ok(None),
        })?
        .map_err(Into::into)
    }

    fn type_in_editing_host(&self, host: NodeHandle, text: &str) -> Result<(), Error> {
        if text.is_empty() {
            return Ok(());
        }
        self.edit_host(host, InputType::InsertText, Some(text), |engine| {
            engine.type_in_editing_host(host, text)
        })
    }

    pub(crate) fn edit_host(
        &self,
        host: NodeHandle,
        input_type: InputType,
        data: Option<&str>,
        apply: impl FnOnce(&mut Engine) -> Result<bool, div_engine::EngineError>,
    ) -> Result<(), Error> {
        self.edit_host_with_transfer(host, input_type, data, None, apply)
    }

    fn edit_host_with_transfer(
        &self,
        host: NodeHandle,
        input_type: InputType,
        data: Option<&str>,
        transfer: Option<&crate::drag_drop::DataTransfer>,
        apply: impl FnOnce(&mut Engine) -> Result<bool, div_engine::EngineError>,
    ) -> Result<(), Error> {
        let event = |name, input_type| {
            let mut event = Event::input(
                name,
                0,
                key_text(input_type, data),
                Modifiers::NONE,
                input_type,
                data,
                false,
            );
            if let Some(transfer) = transfer {
                event.set_data_transfer(transfer.clone());
            }
            event
        };
        let history = matches!(input_type, InputType::HistoryUndo | InputType::HistoryRedo);
        if !history && !self.with_engine_mut(|engine| engine.editing_host_takes_edits(host))? {
            return Ok(());
        }
        let before = event("beforeinput", input_type);
        self.dispatch_to(host, &before)?;
        if before.default_prevented() || self.focused_editing_host()? != Some(host) {
            return Ok(());
        }
        let effective = match input_type {
            InputType::HistoryUndo | InputType::HistoryRedo => {
                self.with_engine_mut(apply)?.then_some(input_type)
            }
            _ => {
                let kind = match input_type {
                    InputType::InsertText => HostEditKind::Typing,
                    InputType::DeleteContentBackward => {
                        HostEditKind::Delete(TextDirection::Backward, TextUnit::Grapheme)
                    }
                    InputType::DeleteContentForward => {
                        HostEditKind::Delete(TextDirection::Forward, TextUnit::Grapheme)
                    }
                    InputType::DeleteWordBackward => {
                        HostEditKind::Delete(TextDirection::Backward, TextUnit::Word)
                    }
                    InputType::DeleteWordForward => {
                        HostEditKind::Delete(TextDirection::Forward, TextUnit::Word)
                    }
                    _ => HostEditKind::Other,
                };
                self.with_engine_mut(|engine| engine.record_host_edit(host, kind, apply))?
                    .map(|kind| match kind {
                        HostEditKind::Delete(direction, unit) => {
                            Self::edit_input_type(EditCommand::Delete { direction, unit })
                                .unwrap_or(input_type)
                        }
                        _ => input_type,
                    })
            }
        };
        if let Some(effective) = effective {
            self.dispatch_to(host, &event("input", effective))?;
        }
        Ok(())
    }

    /// Run editing keys against the page selection in a focused host.
    pub(super) fn editing_host_key(
        &self,
        key_code: i32,
        key: &str,
        modifiers: Modifiers,
    ) -> Result<bool, Error> {
        if (key_code == 13 || key.eq_ignore_ascii_case("Enter"))
            && (modifiers == Modifiers::NONE || modifiers == Modifiers::SHIFT)
        {
            let Some(host) = self.focused_editing_host()? else {
                return Ok(false);
            };
            let paragraph = modifiers == Modifiers::NONE
                && !self.with_engine(|engine| engine.editing_host_is_plaintext(host))??;
            let input_type = if paragraph {
                InputType::InsertParagraph
            } else {
                InputType::InsertLineBreak
            };
            self.edit_host(host, input_type, None, |engine| {
                engine.break_in_editing_host(host, paragraph)
            })?;
            return Ok(true);
        }
        let direction = if key_code == 8 || key.eq_ignore_ascii_case("Backspace") {
            TextDirection::Backward
        } else if key_code == 46 || key.eq_ignore_ascii_case("Delete") {
            TextDirection::Forward
        } else {
            return match self.focused_editing_host()? {
                Some(host) => self.host_caret_key(host, key_code, key, modifiers),
                None => Ok(false),
            };
        };
        if modifiers.contains(Modifiers::ALT) || modifiers.contains(Modifiers::META) {
            return Ok(false);
        }
        let Some(host) = self.focused_editing_host()? else {
            return Ok(false);
        };
        let unit = if modifiers.contains(Modifiers::CTRL) {
            TextUnit::Word
        } else {
            TextUnit::Grapheme
        };
        let input_type = Self::edit_input_type(EditCommand::Delete { direction, unit }).unwrap();
        self.edit_host(host, input_type, None, |engine| {
            engine.delete_in_editing_host(host, direction, unit)
        })?;
        Ok(true)
    }

    /// The Enter key in a text area.
    pub(super) fn enter_line_break(&self) -> Result<(), Error> {
        self.enter_text("\n", TextEntry::LineBreak)
    }

    /// The focused text control, if the user may edit it.
    fn editing_target(&self) -> Result<Option<NodeHandle>, Error> {
        match self.with_engine(Engine::focused)? {
            Some(target) if self.is_editable_target(target)? => Ok(Some(target)),
            _ => Ok(None),
        }
    }

    /// Send `beforeinput`. Whether the edit goes on.
    pub(crate) fn before_edit(
        &self,
        target: NodeHandle,
        input_type: InputType,
        data: Option<&str>,
        composing: bool,
    ) -> Result<bool, Error> {
        let event = Event::input(
            "beforeinput",
            0,
            key_text(input_type, data),
            Modifiers::NONE,
            input_type,
            data,
            composing,
        );
        self.dispatch_to(target, &event)?;
        Ok(!event.default_prevented() && self.editing_target()? == Some(target))
    }

    pub(crate) fn after_edit(
        &self,
        target: NodeHandle,
        input_type: InputType,
        data: Option<&str>,
        composing: bool,
    ) -> Result<(), Error> {
        self.with_engine_mut(|engine| match input_type {
            // Undoing leaves the page where it is (`caret.json`, `undo_far`).
            InputType::HistoryUndo | InputType::HistoryRedo => engine.reveal_caret(target),
            _ => engine.reveal_caret_in_page(target),
        })?;
        self.dispatch_to(
            target,
            &Event::input(
                "input",
                0,
                key_text(input_type, data),
                Modifiers::NONE,
                input_type,
                data,
                composing,
            ),
        )?;
        // What the user typed filters a `list`'s suggestions; one taken
        // from them closes the list.
        if input_type != InputType::InsertReplacementText
            && !composing
            && self.target_is_live(target)?
        {
            self.refresh_suggestions(target)?;
        }
        Ok(())
    }

    fn enter_text(&self, text: &str, entry: TextEntry) -> Result<(), Error> {
        let Some(target) = self.editing_target()? else {
            return Ok(());
        };
        let some = |text: &str| (!text.is_empty()).then(|| text.to_owned());
        let (input_type, data) = match entry {
            TextEntry::Typed => (InputType::InsertText, Some(text.to_owned())),
            TextEntry::Pasted => (InputType::InsertFromPaste, some(text)),
            TextEntry::LineBreak => (InputType::InsertLineBreak, None),
        };
        if !self.before_edit(target, input_type, data.as_deref(), false)? {
            return Ok(());
        }
        let edit = self.mutate_control(target, false, |engine| {
            engine.enter_text(target, text, entry)
        })?;
        let data = match entry {
            TextEntry::Typed if edit.edited => Some(edit.inserted),
            // A paste always reports back, even if nothing went in.
            TextEntry::Pasted => some(&edit.inserted),
            TextEntry::LineBreak if edit.edited => None,
            TextEntry::Typed | TextEntry::LineBreak => return Ok(()),
        };
        self.after_edit(target, input_type, data.as_deref(), false)
    }

    /// Begin an IME edit on the focused text control or editing host. A focus change
    /// commits the edit; later updates cannot move it to a different control.
    /// Listeners see the edit but can't cancel it, as in Chromium.
    pub fn dispatch_composition_start(&self) -> Result<(), Error> {
        self.dispatch_composition_cancel()?;
        let host = self.focused_editing_host()?;
        let Some(target) = host.or(self.editing_target()?) else {
            return Ok(());
        };
        if host.is_some()
            && !self.with_engine_mut(|engine| engine.editing_host_takes_edits(target))?
        {
            return Ok(());
        }
        let generation = self.inner.composition_generation.get().wrapping_add(1);
        self.inner.composition_generation.set(generation);
        self.inner.composition_target.set(Some(target));
        if host.is_some() {
            let replaced = self.with_engine_mut(|engine| {
                let replaced = engine.editing_host_selection_text(target, false)?;
                engine.begin_host_composition(target)?;
                Ok(replaced.unwrap_or_default())
            })?;
            let _step = self.composition_step(CompositionStep::Starting);
            return self.dispatch_to(
                target,
                &Event::editing_host_composition("compositionstart", &replaced),
            );
        }
        let replaced = self.selected_text(target)?.unwrap_or_default();
        let _step = self.composition_step(CompositionStep::Starting);
        self.dispatch_to(target, &Event::composition("compositionstart", &replaced))
    }

    /// Mark what the composition does until the guard drops, which it does
    /// also when a listener panics.
    fn composition_step(&self, step: CompositionStep) -> StepGuard<'_> {
        let cell = &self.inner.composition_step;
        let generation = self.inner.composition_generation.get();
        StepGuard {
            cell,
            previous: cell.replace((step, generation)),
        }
    }

    /// Whether the composition with this generation still edits `target` after
    /// listeners ran. A control that can't be edited any more cancels it.
    fn still_composing(&self, target: NodeHandle, generation: u64) -> Result<bool, Error> {
        if self.inner.composition_generation.get() != generation
            || self.inner.composition_target.get() != Some(target)
        {
            return Ok(false);
        }
        if self.is_editable_target(target)? {
            return Ok(true);
        }
        self.dispatch_composition_cancel()?;
        Ok(false)
    }

    /// Replace the active edit's preview. An empty preview clears its visible
    /// text while retaining the edit for a later commit or cancellation.
    pub fn dispatch_composition_update(&self, text: &str) -> Result<(), Error> {
        let Some(target) = self.active_composition_target()? else {
            return Ok(());
        };
        if self.host_composition_text(target)?.is_some() {
            return self.update_editing_host_composition(target, text, false);
        }
        let generation = self.inner.composition_generation.get();
        let input_type = InputType::InsertCompositionText;
        {
            let _step = self.composition_step(CompositionStep::Updating);
            self.dispatch_to(target, &Event::composition("compositionupdate", text))?;
            if !self.still_composing(target, generation)? {
                return Ok(());
            }
            if !text.is_empty() {
                self.before_edit(target, input_type, Some(text), true)?;
                if !self.still_composing(target, generation)? {
                    return Ok(());
                }
            }
        }
        self.mutate_control(target, false, |engine| {
            engine.update_composition(target, text)
        })?;
        if text.is_empty() {
            self.with_engine_mut(|engine| engine.reveal_caret_in_page(target))?;
        } else {
            let _step = self.composition_step(CompositionStep::Updated);
            self.after_edit(target, input_type, Some(text), true)?;
        }
        // A listener took the focus away before the text went in. The text
        // stays, and the composition ends without another event.
        if self.inner.composition_generation.get() == generation
            && self.inner.composition_target.get() == Some(target)
            && self.with_engine(Engine::focused)? != Some(target)
        {
            self.keep_composition()?;
        }
        Ok(())
    }

    /// Commit the final text, which may differ from the last preview. Empty
    /// text ends the edit without any.
    pub fn dispatch_composition_end(&self, text: &str) -> Result<(), Error> {
        let Some(target) = self.active_composition_target()? else {
            return Ok(());
        };
        if self.host_composition_text(target)?.is_some() {
            return self.update_editing_host_composition(target, text, true);
        }
        let generation = self.inner.composition_generation.get();
        let input_type = InputType::InsertCompositionText;
        let start = self.composition_start(target)?;
        let goes_on = {
            let _step = self.composition_step(CompositionStep::Committing);
            let mut goes_on = true;
            if !text.is_empty() {
                self.dispatch_to(target, &Event::composition("compositionupdate", text))?;
                goes_on = self.still_composing(target, generation)?;
            }
            // `beforeinput` follows also when the listener above took the
            // focus away, but not when it started another composition.
            if self.inner.composition_generation.get() == generation
                && self.target_is_live(target)?
            {
                self.before_edit(target, input_type, Some(text), true)?;
                goes_on = goes_on && self.still_composing(target, generation)?;
            }
            goes_on
        };
        if !goes_on {
            // The preview stayed when a listener took the focus away. The
            // caret goes where the final text would have ended.
            if self.inner.composition_generation.get() == generation
                && self.inner.composition_target.get().is_none()
                && self.is_editable_target(target)?
            {
                self.mutate_control(target, true, |engine| {
                    engine.place_caret_within(target, start + text.len())
                })?;
            }
            return Ok(());
        }
        let inserted = self.mutate_control(target, false, |engine| {
            engine.commit_composition(target, text)
        })?;
        self.inner.composition_target.set(None);
        let data = (!text.is_empty()).then_some(inserted.as_str());
        self.after_edit(target, input_type, data, true)?;
        if self.target_is_live(target)? {
            self.dispatch_to(target, &Event::composition("compositionend", text))?;
        }
        Ok(())
    }

    fn host_composition_text(&self, target: NodeHandle) -> Result<Option<String>, Error> {
        self.with_engine(|engine| engine.host_composition_text(target).map(str::to_owned))
    }

    fn update_editing_host_composition(
        &self,
        target: NodeHandle,
        text: &str,
        commit: bool,
    ) -> Result<(), Error> {
        let generation = self.inner.composition_generation.get();
        let preview = self.host_composition_text(target)?.unwrap_or_default();
        let still_active = || -> Result<bool, Error> {
            Ok(self.inner.composition_generation.get() == generation
                && self.inner.composition_target.get() == Some(target)
                && self.focused_editing_host()? == Some(target))
        };
        let input = |name, data| {
            Event::input(
                name,
                0,
                data,
                Modifiers::NONE,
                InputType::InsertCompositionText,
                data,
                true,
            )
        };
        {
            let _step = self.composition_step(if commit {
                CompositionStep::Committing
            } else {
                CompositionStep::Updating
            });
            self.with_engine_mut(|engine| engine.select_host_composition(target))?;
            self.dispatch_to(
                target,
                &Event::editing_host_composition("compositionupdate", text),
            )?;
            if !still_active()? {
                return Ok(());
            }
            self.dispatch_to(target, &input("beforeinput", Some(text)))?;
            if !still_active()? {
                return Ok(());
            }
        }
        let changed =
            self.with_engine_mut(|engine| engine.update_host_composition(target, text))?;
        if commit {
            self.with_engine_mut(|engine| engine.finish_host_composition(target, true))?;
            self.inner.composition_target.set(None);
        }
        if changed {
            let plain = self.with_engine(|engine| engine.editing_host_is_plaintext(target))??;
            let data = if !text.is_empty() {
                Some(text)
            } else if !plain && !preview.is_empty() {
                Some(preview.as_str())
            } else {
                None
            };
            let _step = self.composition_step(CompositionStep::Updated);
            self.dispatch_to(target, &input("input", data))?;
        }
        if commit
            && self.target_is_live(target)?
            && self.inner.composition_generation.get() == generation
        {
            self.dispatch_to(
                target,
                &Event::editing_host_composition("compositionend", text),
            )?;
        }
        Ok(())
    }

    /// Where the composition's text begins, or the selection before a preview.
    fn composition_start(&self, target: NodeHandle) -> Result<usize, Error> {
        Ok(self.with_engine(|engine| {
            engine.control_state(target).map(|state| {
                state.map_or(0, |state| {
                    state.composition.unwrap_or_else(|| state.selection()).0
                })
            })
        })??)
    }

    /// End the composition and keep its preview, without events. Returns the
    /// control and the preview.
    fn keep_composition(&self) -> Result<Option<(NodeHandle, String)>, Error> {
        let Some(target) = self.inner.composition_target.take() else {
            return Ok(None);
        };
        if !self.target_is_live(target)? {
            return Ok(None);
        }
        let text = self.mutate_control(target, false, |engine| engine.keep_composition(target))?;
        Ok(Some((target, text.unwrap_or_default())))
    }

    /// End the composition in the editing host `target` as its window loses
    /// the focus: the preview stays as one step of the undo list, and an
    /// empty one leaves the content as before it. Returns the preview, or
    /// `None` when `target` isn't an editing host with a composition.
    pub(crate) fn keep_host_composition(
        &self,
        target: NodeHandle,
    ) -> Result<Option<String>, Error> {
        let Some(preview) = self.host_composition_text(target)? else {
            return Ok(None);
        };
        let keeps = !preview.is_empty();
        self.with_engine_mut(|engine| engine.finish_host_composition(target, keeps))?;
        Ok(Some(preview))
    }

    /// Commit the preview as it is, as Chromium does when the focus leaves. A
    /// listener of the composition's own events that moves the focus doesn't
    /// start a second commit.
    pub(super) fn commit_composition_preview(&self) -> Result<(), Error> {
        let Some(target) = self.active_composition_target()? else {
            return Ok(());
        };
        let step = match self.inner.composition_step.get() {
            (step, generation) if generation == self.inner.composition_generation.get() => step,
            _ => CompositionStep::Idle,
        };
        if let Some(preview) = self.host_composition_text(target)? {
            return match step {
                CompositionStep::Idle if !preview.is_empty() => {
                    self.dispatch_composition_end(&preview)
                }
                CompositionStep::Updated | CompositionStep::Committing => {
                    self.with_engine_mut(|engine| engine.finish_host_composition(target, true))?;
                    self.inner.composition_target.set(None);
                    self.dispatch_to(
                        target,
                        &Event::editing_host_composition("compositionend", &preview),
                    )
                }
                _ => self.dispatch_composition_cancel(),
            };
        }
        match step {
            CompositionStep::Idle => {
                let preview = self.with_engine(|engine| {
                    engine.control_state(target).map(|state| {
                        state
                            .and_then(|state| Some((state, state.composition?)))
                            .map(|(state, (start, end))| state.value[start..end].to_owned())
                    })
                })??;
                match preview {
                    Some(preview) => self.dispatch_composition_end(&preview),
                    None => self.dispatch_composition_cancel(),
                }
            }
            CompositionStep::Starting => {
                self.inner.composition_target.set(None);
                Ok(())
            }
            CompositionStep::Updating => Ok(()),
            CompositionStep::Updated => match self.keep_composition()? {
                Some((target, text)) => {
                    self.dispatch_to(target, &Event::composition("compositionend", &text))
                }
                None => Ok(()),
            },
            CompositionStep::Committing => self.keep_composition().map(|_| ()),
        }
    }

    /// Cancel an active IME edit without generating an `input` event or an
    /// undo entry. Native platform adapters also call this on focus loss.
    pub fn dispatch_composition_cancel(&self) -> Result<(), Error> {
        let Some(target) = self.inner.composition_target.take() else {
            return Ok(());
        };
        if self.host_composition_text(target)?.is_some() {
            self.with_engine_mut(|engine| engine.finish_host_composition(target, false))?;
            if self.target_is_live(target)? {
                self.dispatch_to(
                    target,
                    &Event::editing_host_composition("compositionend", ""),
                )?;
            }
            return Ok(());
        }
        if !self.target_is_live(target)? {
            return Ok(());
        }
        self.mutate_control(target, false, |engine| engine.cancel_composition(target))?;
        self.dispatch_to(target, &Event::composition("compositionend", ""))
    }

    fn active_composition_target(&self) -> Result<Option<NodeHandle>, Error> {
        let Some(target) = self.inner.composition_target.get() else {
            return Ok(None);
        };
        if self.editing_target()? == Some(target) || self.focused_editing_host()? == Some(target) {
            return Ok(Some(target));
        }
        self.dispatch_composition_cancel()?;
        Ok(None)
    }

    /// The clipboard's text: the system's while the app runs in a window,
    /// else this document's own.
    pub fn clipboard_text(&self) -> Result<String, Error> {
        if crate::clipboard::is_native() {
            return crate::clipboard::read_text();
        }
        Ok(self
            .inner
            .clipboard
            .try_borrow()
            .map_err(|_| Error::ReentrantMutation)?
            .clone())
    }

    /// Replace the text on the clipboard that [`Self::clipboard_text`] reads.
    /// Fails if another program keeps using the system's clipboard.
    pub fn set_clipboard_text(&self, text: impl Into<String>) -> Result<(), Error> {
        let text = text.into();
        if crate::clipboard::is_native() {
            return crate::clipboard::write_text(text);
        }
        *self
            .inner
            .clipboard
            .try_borrow_mut()
            .map_err(|_| Error::ReentrantMutation)? = text;
        Ok(())
    }

    /// The text selected in a control, if it has any selected.
    fn selected_text(&self, target: NodeHandle) -> Result<Option<String>, Error> {
        self.with_engine(|engine| {
            engine.control_state(target).map(|state| {
                state
                    .filter(|state| {
                        matches!(
                            state.role,
                            FormControlRole::TextInput | FormControlRole::TextArea
                        )
                    })
                    .and_then(|state| {
                        let (start, end) = state.selection();
                        (start < end).then(|| state.value[start..end].to_owned())
                    })
            })
        })?
        .map_err(Into::into)
    }

    /// Copy the focused control's selection, and with `cut` delete it. With
    /// only a caret, or in a password field, the clipboard stays as it is and
    /// nothing is deleted. Text that the clipboard did not take stays too.
    pub(crate) fn copy_selection(&self, cut: bool) -> Result<(), Error> {
        if let Some(host) = self.focused_editing_host()? {
            let Some(text) =
                self.with_engine_mut(|engine| engine.editing_host_selection_text(host, true))?
            else {
                return Ok(());
            };
            let transfer = crate::drag_drop::DataTransfer::clipboard(None);
            if !self.dispatch_editing_clipboard(
                host,
                if cut { "cut" } else { "copy" },
                &transfer,
            )? {
                if transfer.types().iter().any(|format| format == "text/plain") {
                    self.set_clipboard_text(transfer.get_data("text/plain"))?;
                }
                return Ok(());
            }
            if !cut {
                return self.set_clipboard_text(text);
            }
            let mut stored = Ok(());
            self.edit_host(host, InputType::DeleteByCut, None, |engine| {
                stored = self.set_clipboard_text(text);
                if stored.is_err() {
                    return Ok(false);
                }
                engine.cut_editing_host(host)
            })?;
            return stored;
        }
        let Some(target) = self.focused_text_control()? else {
            return if cut { Ok(()) } else { self.copy_page_text() };
        };
        let password = self.with_engine(|engine| {
            engine
                .control_state(target)
                .map(|state| state.is_some_and(|state| state.password))
        })??;
        let Some(selection) = self.selected_text(target)?.filter(|_| !password) else {
            return Ok(());
        };
        if cut && self.editing_target()? != Some(target) {
            return Ok(());
        }
        self.set_clipboard_text(selection)?;
        if !cut || !self.before_edit(target, InputType::DeleteByCut, None, false)? {
            return Ok(());
        }
        if self
            .mutate_control(target, false, |engine| engine.cut_text(target))?
            .edited
        {
            self.after_edit(target, InputType::DeleteByCut, None, false)?;
        }
        Ok(())
    }

    fn dispatch_editing_clipboard(
        &self,
        target: NodeHandle,
        kind: &str,
        transfer: &crate::drag_drop::DataTransfer,
    ) -> Result<bool, Error> {
        let mut event = Event::keyboard(kind, 0, None, Modifiers::NONE);
        event.set_data_transfer(transfer.clone());
        self.dispatch_to(target, &event)?;
        Ok(!event.default_prevented())
    }

    pub(crate) fn paste_clipboard(&self) -> Result<(), Error> {
        if let Some(host) = self.focused_editing_host()? {
            let Ok(text) = self.clipboard_text() else {
                return Ok(());
            };
            let text = text.replace("\r\n", "\n").replace('\r', "\n");
            let transfer = crate::drag_drop::DataTransfer::clipboard(Some(&text));
            if !self.dispatch_editing_clipboard(host, "paste", &transfer)?
                || self.focused_editing_host()? != Some(host)
                || text.is_empty()
            {
                return Ok(());
            }
            let plaintext = self.with_engine(|engine| engine.editing_host_is_plaintext(host))??;
            return self.edit_host_with_transfer(
                host,
                InputType::InsertFromPaste,
                plaintext.then_some(text.as_str()),
                (!plaintext).then_some(&transfer),
                |engine| engine.paste_in_editing_host(host, &text),
            );
        }
        if self.editing_target()?.is_none() {
            return Ok(());
        }
        // Without text on it, or while another program uses it, the clipboard
        // has nothing to paste.
        let Ok(text) = self.clipboard_text() else {
            return Ok(());
        };
        self.enter_text(&text, TextEntry::Pasted)
    }

    pub(crate) fn edit_focused(&self, command: EditCommand) -> Result<(), Error> {
        if matches!(command, EditCommand::Undo | EditCommand::Redo) {
            if let Some(host) = self.focused_editing_host()? {
                let redo = command == EditCommand::Redo;
                if !self.with_engine(|engine| engine.can_traverse_host_history(host, redo))? {
                    return Ok(());
                }
                let input_type = if redo {
                    InputType::HistoryRedo
                } else {
                    InputType::HistoryUndo
                };
                return self.edit_host(host, input_type, None, |engine| {
                    engine.traverse_host_history(host, redo)
                });
            }
        }

        let Some(target) = self.with_engine(Engine::focused)? else {
            return Ok(());
        };
        if let Some(input_type) = Self::edit_input_type(command) {
            if self.editing_target()? != Some(target) {
                return Ok(());
            }
            let (undo, redo) = self.with_engine(|engine| engine.text_history(target))??;
            let nothing = match command {
                EditCommand::Undo => !undo,
                EditCommand::Redo => !redo,
                _ => false,
            };
            if nothing || !self.before_edit(target, input_type, None, false)? {
                return Ok(());
            }
        }
        match self.edit_control(target, command) {
            // Keyboard editing on a noneditable focused control has no effect.
            Err(Error::Engine(div_engine::EngineError::NotEditable)) => Ok(()),
            result => result,
        }
    }

    pub(crate) fn edit_control(
        &self,
        target: NodeHandle,
        command: EditCommand,
    ) -> Result<(), Error> {
        let before = self.caret_place(target)?;
        let edit: TextEdit = self.mutate_control(target, true, |engine| {
            engine.edit_text_with_result(target, command)
        })?;
        match Self::edit_input_type(command) {
            Some(_) if edit.joined_word_deletion => {
                self.after_edit(target, InputType::DeleteWordBackward, None, false)
            }
            Some(input_type) if edit.edited => self.after_edit(target, input_type, None, false),
            _ if matches!(command, EditCommand::Move { .. })
                && self.caret_place(target)? != before =>
            {
                self.with_engine_mut(|engine| engine.reveal_caret_in_page(target))
            }
            _ => self.with_engine_mut(|engine| engine.reveal_caret(target)),
        }
    }

    /// The two ends of a control's selection.
    fn caret_place(&self, target: NodeHandle) -> Result<Option<(usize, usize)>, Error> {
        Ok(self.with_engine(|engine| {
            engine
                .control_state(target)
                .map(|state| state.map(|state| (state.selection_anchor, state.selection_focus)))
        })??)
    }

    fn edit_input_type(command: EditCommand) -> Option<InputType> {
        match command {
            EditCommand::Delete {
                direction: TextDirection::Backward,
                unit: TextUnit::Word,
            } => Some(InputType::DeleteWordBackward),
            EditCommand::Delete {
                direction: TextDirection::Forward,
                unit: TextUnit::Word,
            } => Some(InputType::DeleteWordForward),
            EditCommand::Delete {
                direction: TextDirection::Backward,
                unit: TextUnit::Line,
            } => Some(InputType::DeleteSoftLineBackward),
            EditCommand::Delete {
                direction: TextDirection::Forward,
                unit: TextUnit::Line,
            } => Some(InputType::DeleteSoftLineForward),
            EditCommand::Delete {
                direction: TextDirection::Backward,
                ..
            } => Some(InputType::DeleteContentBackward),
            EditCommand::Delete {
                direction: TextDirection::Forward,
                ..
            } => Some(InputType::DeleteContentForward),
            EditCommand::Undo => Some(InputType::HistoryUndo),
            EditCommand::Redo => Some(InputType::HistoryRedo),
            _ => None,
        }
    }

    /// The default action of a caret or deletion key in a text control.
    /// Whether the control used the key.
    pub(super) fn text_key(
        &self,
        target: NodeHandle,
        key_code: i32,
        key: &str,
        modifiers: Modifiers,
    ) -> Result<bool, Error> {
        let control = modifiers.contains(Modifiers::CTRL);
        let extend = modifiers.contains(Modifiers::SHIFT);
        let is = |code: i32, name: &str| key_code == code || key.eq_ignore_ascii_case(name);
        let unit = if control {
            TextUnit::Word
        } else {
            TextUnit::Grapheme
        };
        for (code, name, direction) in [
            (8, "backspace", TextDirection::Backward),
            (46, "delete", TextDirection::Forward),
        ] {
            if is(code, name) {
                // Shift+Delete is the old shortcut of cut.
                if code == 46 && extend && !control {
                    self.copy_selection(true)?;
                } else {
                    self.edit_focused(EditCommand::Delete { direction, unit })?;
                }
                return Ok(true);
            }
        }
        if is(45, "insert") && (control != extend) {
            if control {
                self.copy_selection(false)?;
            } else {
                self.paste_clipboard()?;
            }
            return Ok(true);
        }
        // Without a caret there is nothing to move, and the key scrolls.
        if !self.is_editable_target(target)? {
            return Ok(false);
        }
        let left = is(37, "arrowleft");
        if left || is(39, "arrowright") {
            let rtl = self.with_engine(|engine| {
                engine
                    .computed_style(target)
                    .map(|style| style.direction == div_style::Direction::Rtl)
            })??;
            let direction = if left == rtl {
                TextDirection::Forward
            } else {
                TextDirection::Backward
            };
            self.edit_focused(EditCommand::Move {
                direction,
                unit,
                extend,
            })?;
            return Ok(true);
        }
        for (code, name, direction) in [
            (36, "home", TextDirection::Backward),
            (35, "end", TextDirection::Forward),
        ] {
            if is(code, name) {
                self.edit_focused(EditCommand::Move {
                    direction,
                    unit: if control {
                        TextUnit::Document
                    } else {
                        TextUnit::Line
                    },
                    extend,
                })?;
                return Ok(true);
            }
        }
        let step = if is(38, "arrowup") {
            if control {
                CaretMove::ParagraphUp
            } else {
                CaretMove::LineUp
            }
        } else if is(40, "arrowdown") {
            if control {
                CaretMove::ParagraphDown
            } else {
                CaretMove::LineDown
            }
        } else if is(33, "pageup") {
            CaretMove::PageUp
        } else if is(34, "pagedown") {
            CaretMove::PageDown
        } else {
            return Ok(false);
        };
        self.move_in_control(target, step, extend)
    }

    /// Move the caret of a text control. Whether that uses the key: a page key
    /// with nowhere to go scrolls.
    pub(crate) fn move_in_control(
        &self,
        target: NodeHandle,
        step: CaretMove,
        extend: bool,
    ) -> Result<bool, Error> {
        let page = matches!(step, CaretMove::PageUp | CaretMove::PageDown);
        let moved = self.mutate_control(target, true, |engine| {
            engine.move_caret(target, step, extend)
        });
        match moved {
            Ok(moved) => {
                if moved == Some(true) {
                    self.with_engine_mut(|engine| engine.reveal_caret_in_page(target))?;
                }
                Ok(!page || moved == Some(true))
            }
            Err(Error::Engine(div_engine::EngineError::NotEditable)) => Ok(!page),
            Err(error) => Err(error),
        }
    }

    /// The caret of the focused control that the user may edit, for the
    /// system's input methods.
    #[cfg(any(
        all(feature = "linux", target_os = "linux"),
        all(feature = "macos", target_os = "macos"),
        all(feature = "windows", target_os = "windows")
    ))]
    pub(crate) fn text_input_area(&self) -> Result<Option<div_platform::TextInputArea>, Error> {
        if let Some(host) = self.focused_editing_host()? {
            let caret = self.with_engine_mut(|engine| engine.editing_caret_client_rect(host))?;
            return Ok(caret.map(|rect| div_platform::TextInputArea {
                x: rect.x,
                y: rect.y,
                width: rect.width,
                height: rect.height,
                password: false,
            }));
        }
        let Some(target) = self.editing_target()? else {
            return Ok(None);
        };
        let password = self.with_engine(|engine| {
            engine
                .control_state(target)
                .map(|state| state.is_some_and(|state| state.password))
        })??;
        let caret = self.with_engine_mut(|engine| engine.caret_client_rect(target))?;
        Ok(
            caret.map(|(x, y, width, height)| div_platform::TextInputArea {
                x,
                y,
                width,
                height,
                password,
            }),
        )
    }

    /// The default action of the primary button's press on a text control.
    pub(super) fn press_text(
        &self,
        target: NodeHandle,
        (x, y): (f32, f32),
        clicks: u32,
        modifiers: Modifiers,
    ) -> Result<(), Error> {
        if !self.target_is_live(target)? || self.with_engine(Engine::focused)? != Some(target) {
            return Ok(());
        }
        let extend = modifiers.contains(Modifiers::SHIFT);
        self.mutate_control(target, true, |engine| {
            engine.press_text(target, x, y, clicks, extend)
        })?;
        Ok(())
    }

    /// Extend the selection that a press began.
    pub(super) fn drag_text(&self, x: f32, y: f32) -> Result<(), Error> {
        let Some(target) = self.with_engine(Engine::pressed_text)? else {
            return Ok(());
        };
        self.mutate_control(target, true, |engine| engine.drag_text(x, y))
    }

    pub(super) fn release_text(&self) -> Result<(), Error> {
        let Some(target) = self.with_engine(Engine::pressed_text)? else {
            return Ok(());
        };
        let drop = self.mutate_control(target, true, |engine| engine.release_text())?;
        let (Some(offset), Some(text)) = (drop, self.selected_text(target)?) else {
            return Ok(());
        };
        if self.editing_target()? != Some(target)
            || !self.before_edit(target, InputType::DeleteByDrag, None, false)?
            || !self.before_edit(target, InputType::InsertFromDrop, Some(&text), false)?
        {
            return Ok(());
        }
        let before = self.selected_text(target)?;
        // A listener that changed the selection has cancelled the move.
        if before.as_ref() != Some(&text) {
            return Ok(());
        }
        self.mutate_control(target, true, |engine| {
            engine.move_selected_text(target, offset)
        })?;
        self.after_edit(target, InputType::InsertFromDrop, Some(&text), false)
    }
}

/// The text of the key: what goes in, and a line break, whose `data` is null.
fn key_text(input_type: InputType, data: Option<&str>) -> Option<&str> {
    match input_type {
        InputType::InsertLineBreak => Some("\n"),
        _ => data,
    }
}

/// What a composition is doing while its events reach listeners.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(super) enum CompositionStep {
    #[default]
    Idle,
    /// `compositionstart`.
    Starting,
    /// `compositionupdate` and `beforeinput` of a preview.
    Updating,
    /// `input` of a preview, whose text is in the control.
    Updated,
    /// `compositionupdate` and `beforeinput` of the final text.
    Committing,
}

/// Restores the previous step.
struct StepGuard<'a> {
    cell: &'a std::cell::Cell<(CompositionStep, u64)>,
    previous: (CompositionStep, u64),
}

impl Drop for StepGuard<'_> {
    fn drop(&mut self) {
        self.cell.set(self.previous);
    }
}
