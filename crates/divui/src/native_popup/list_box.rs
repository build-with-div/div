//! The keyboard and the pointer in a select that shows its options as a list.

use div_engine::NodeHandle;

use super::options::moved;
use crate::document::Document;
use crate::{Error, Modifiers};

/// What a list box remembers between events.
#[derive(Debug, Clone, Copy)]
pub(crate) struct ListBoxState {
    select: NodeHandle,
    /// Where a range of options starts.
    anchor: Option<usize>,
    /// The option the keyboard is at.
    active: Option<usize>,
    /// While the main button is down: whether the drag chooses or, with Ctrl
    /// on a chosen option, unchooses.
    dragging: Option<bool>,
    /// Whether the options changed since the button went down.
    changed: bool,
}

impl Document {
    fn list_box_state(&self, select: NodeHandle) -> Result<ListBoxState, Error> {
        if let Some(state) = self.inner.native_popups.list_box.get() {
            if state.select == select {
                return Ok(state);
            }
        }
        let chosen = self.with_engine(|engine| engine.selected_indices(select))??;
        Ok(ListBoxState {
            select,
            anchor: chosen.first().copied(),
            active: chosen.last().copied(),
            dragging: None,
            changed: false,
        })
    }

    fn is_multiple(&self, select: NodeHandle) -> Result<bool, Error> {
        Ok(self.with_engine(|engine| {
            engine
                .attribute(select, "multiple")
                .map(|value| value.is_some())
        })??)
    }

    /// The options that can be chosen between `from` and `to`.
    fn option_range(
        &self,
        select: NodeHandle,
        from: usize,
        to: usize,
    ) -> Result<Vec<usize>, Error> {
        let rows = self.with_engine(|engine| engine.select_rows(select))??;
        let range = from.min(to)..=from.max(to);
        Ok(rows
            .iter()
            .filter(|row| !row.disabled)
            .filter_map(|row| row.index)
            .filter(|index| range.contains(index))
            .collect())
    }

    /// The main button went down in a list box.
    pub(super) fn press_list_box(
        &self,
        select: NodeHandle,
        y: f32,
        modifiers: Modifiers,
    ) -> Result<(), Error> {
        let mut state = self.list_box_state(select)?;
        let Some(at) = self.with_engine_mut(|engine| engine.list_box_option_at(select, y))? else {
            return Ok(());
        };
        let multiple = self.is_multiple(select)?;
        let mut chosen = self.with_engine(|engine| engine.selected_indices(select))??;
        let mut chooses = true;
        if multiple && self.adds_to_choice(modifiers) {
            if chosen.contains(&at) {
                chooses = false;
                chosen.retain(|index| *index != at);
            } else {
                chosen.push(at);
            }
            state.anchor = Some(at);
        } else if multiple && modifiers.contains(Modifiers::SHIFT) {
            chosen = self.option_range(select, state.anchor.unwrap_or(at), at)?;
        } else {
            chosen = vec![at];
            state.anchor = Some(at);
        }
        state.active = Some(at);
        state.dragging = Some(chooses);
        state.changed = self.with_engine_mut(|engine| engine.choose_options(select, &chosen))?;
        self.inner.native_popups.list_box.set(Some(state));
        Ok(())
    }

    /// The pointer moved with the main button down.
    pub(crate) fn drag_list_box(&self, y: f32) -> Result<(), Error> {
        let Some(mut state) = self.inner.native_popups.list_box.get() else {
            return Ok(());
        };
        let Some(chooses) = state.dragging else {
            return Ok(());
        };
        if !self.target_is_live(state.select)? {
            return Ok(());
        }
        let select = state.select;
        let Some(at) = self.with_engine_mut(|engine| engine.list_box_option_at(select, y))? else {
            return Ok(());
        };
        if state.active == Some(at) {
            return Ok(());
        }
        state.active = Some(at);
        if self.is_multiple(select)? {
            let range = self.option_range(select, state.anchor.unwrap_or(at), at)?;
            let chosen = if chooses {
                range
            } else {
                let mut chosen = self.with_engine(|engine| engine.selected_indices(select))??;
                chosen.retain(|index| !range.contains(index));
                chosen
            };
            state.changed |=
                self.with_engine_mut(|engine| engine.choose_options(select, &chosen))?;
        } else {
            state.changed |= self.with_engine_mut(|engine| engine.choose_options(select, &[at]))?;
        }
        self.inner.native_popups.list_box.set(Some(state));
        Ok(())
    }

    /// The main button came up: the list box tells what it changed.
    pub(crate) fn release_list_box(&self) -> Result<(), Error> {
        let Some(mut state) = self.inner.native_popups.list_box.get() else {
            return Ok(());
        };
        let changed = state.dragging.take().is_some() && std::mem::take(&mut state.changed);
        self.inner.native_popups.list_box.set(Some(state));
        if changed && self.target_is_live(state.select)? {
            self.notify_control_activation(state.select)?;
        }
        Ok(())
    }

    /// A key that moves or chooses in a list box.
    pub(super) fn list_box_key(
        &self,
        select: NodeHandle,
        code: i32,
        name: &str,
        modifiers: Modifiers,
    ) -> Result<bool, Error> {
        let mut state = self.list_box_state(select)?;
        let multiple = self.is_multiple(select)?;
        let control = modifiers.contains(Modifiers::CTRL);
        let (rows, size) = self.with_engine(|engine| {
            Ok::<_, div_engine::EngineError>((
                engine.select_rows(select)?,
                engine.list_box_rows(select)?,
            ))
        })??;
        let page = (size as isize - 1).max(1);
        let count = match (code, name) {
            (38 | 37, _) | (_, "ArrowUp" | "ArrowLeft") => -1,
            (40 | 39, _) | (_, "ArrowDown" | "ArrowRight") => 1,
            (33, _) | (_, "PageUp") => -page,
            (34, _) | (_, "PageDown") => page,
            (36, _) | (_, "Home") => -(rows.len() as isize),
            (35, _) | (_, "End") => rows.len() as isize,
            (32, _) | (_, " ") if multiple && control => {
                let Some(active) = state.active else {
                    return Ok(true);
                };
                let mut chosen = self.with_engine(|engine| engine.selected_indices(select))??;
                if chosen.contains(&active) {
                    chosen.retain(|index| *index != active);
                } else {
                    chosen.push(active);
                }
                state.anchor = Some(active);
                self.inner.native_popups.list_box.set(Some(state));
                self.choose_as_user(select, &chosen)?;
                return Ok(true);
            }
            (65, _) | (_, "a" | "A") if multiple && self.adds_to_choice(modifiers) => {
                let all = self.option_range(select, 0, usize::MAX)?;
                self.choose_as_user(select, &all)?;
                return Ok(true);
            }
            _ => return Ok(false),
        };
        // From nothing, a step down goes to the first option and a step up to
        // the last; Home and End go to theirs.
        let from = match (state.active, name) {
            (None, "Home") => rows.iter().rev().find_map(|row| row.index),
            (None, "End") => rows.iter().find_map(|row| row.index),
            (active, _) => active,
        };
        let Some(to) = moved(&rows, from, count) else {
            return Ok(true);
        };
        state.active = Some(to);
        let chosen = if multiple && control {
            None
        } else if multiple && modifiers.contains(Modifiers::SHIFT) {
            let anchor = *state.anchor.get_or_insert(to);
            Some(self.option_range(select, anchor, to)?)
        } else {
            state.anchor = Some(to);
            Some(vec![to])
        };
        self.inner.native_popups.list_box.set(Some(state));
        if let Some(chosen) = chosen {
            self.choose_as_user(select, &chosen)?;
            self.reveal_option(select, to)?;
        }
        Ok(true)
    }

    /// Choose the option a typed letter leads to.
    pub(super) fn list_box_letter(&self, select: NodeHandle, letter: char) -> Result<(), Error> {
        let mut state = self.list_box_state(select)?;
        let rows = self.with_engine(|engine| engine.select_rows(select))??;
        let found =
            self.inner
                .native_popups
                .typeahead
                .borrow_mut()
                .find(letter, &rows, state.active);
        if let Some(found) = found {
            state.active = Some(found);
            state.anchor = Some(found);
            self.inner.native_popups.list_box.set(Some(state));
            self.choose_as_user(select, &[found])?;
            self.reveal_option(select, found)?;
        }
        Ok(())
    }

    /// Scroll a list box, and nothing around it, until an option is in sight.
    fn reveal_option(&self, select: NodeHandle, index: usize) -> Result<(), Error> {
        if !self.target_is_live(select)? {
            return Ok(());
        }
        self.with_engine_mut(|engine| engine.reveal_list_option(select, index))
    }
}
