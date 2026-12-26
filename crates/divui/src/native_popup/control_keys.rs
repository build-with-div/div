//! What keys and presses do in the native controls themselves: closed
//! selects, list boxes, ranges and number fields, and what opens a picker.

use div_dom::{ElementTag, FormControlRole};
use div_engine::{NodeHandle, RangeMove};

use super::options::moved;
use crate::document::Document;
use crate::{Error, Event, Modifiers};

/// How far Page Up and Page Down go in a closed select.
const SELECT_PAGE: isize = 3;

/// How long a held arrow of a number field waits before it steps again, and
/// how often it steps then (form-extras-v1, `number`: steps at 2ms, 258ms,
/// then about every 50ms).
const SPIN_DELAY_MS: f64 = 250.0;
const SPIN_PERIOD_MS: f64 = 50.0;

impl Document {
    fn role_of(&self, control: NodeHandle) -> Result<Option<FormControlRole>, Error> {
        self.with_engine(|engine| {
            let state = engine.control_state(control).ok().flatten();
            state.map(|state| state.role)
        })
    }

    /// The default of a keydown in a native control. Returns whether it has
    /// one.
    pub(crate) fn native_control_key(
        &self,
        target: NodeHandle,
        code: i32,
        name: &str,
        modifiers: Modifiers,
    ) -> Result<bool, Error> {
        if !self.target_is_live(target)? {
            return Ok(false);
        }
        let is = |wanted: i32, text: &str| code == wanted || name == text;
        let (up, down) = (is(38, "ArrowUp"), is(40, "ArrowDown"));
        let (left, right) = (is(37, "ArrowLeft"), is(39, "ArrowRight"));
        let alt = modifiers.contains(Modifiers::ALT);
        let command = modifiers.contains(Modifiers::CTRL) || modifiers.contains(Modifiers::META);
        let opens = is(115, "F4") || alt && down;
        match self.role_of(target)? {
            Some(FormControlRole::Select) => {
                if self.with_engine(|engine| engine.is_effectively_disabled(target))?? {
                    return Ok(false);
                }
                if self.with_engine(|engine| engine.is_list_box(target))? {
                    return self.list_box_key(target, code, name, modifiers);
                }
                if opens || alt && up {
                    self.open_select(target)?;
                    return Ok(true);
                }
                if command || alt {
                    return Ok(false);
                }
                let rows = self.with_engine(|engine| engine.select_rows(target))??;
                let home = is(36, "Home");
                let count = if up || left {
                    -1
                } else if down || right {
                    1
                } else if is(33, "PageUp") {
                    -SELECT_PAGE
                } else if is(34, "PageDown") {
                    SELECT_PAGE
                } else if home {
                    -(rows.len() as isize)
                } else if is(35, "End") {
                    rows.len() as isize
                } else {
                    return Ok(false);
                };
                let at = self.with_engine(|engine| engine.selected_indices(target))??;
                let to = match at.first().copied() {
                    Some(at) => moved(&rows, Some(at), count),
                    None if home => moved(&rows, None, 1),
                    None if count < 0 => None,
                    None => {
                        // Forward navigation starts before option zero. Count
                        // disabled options toward the jump but don't pick one.
                        let mut to = None;
                        for row in rows.iter().filter(|row| !row.disabled) {
                            if let Some(index) = row.index {
                                to = Some(index);
                                if index >= count as usize - 1 {
                                    break;
                                }
                            }
                        }
                        to
                    }
                };
                if let Some(to) = to {
                    self.choose_as_user(target, &[to])?;
                }
                Ok(true)
            }
            Some(FormControlRole::Range) if !command && !alt => {
                let reversed = (left || right)
                    && self.with_engine(|engine| {
                        engine
                            .computed_style(target)
                            .map(|style| style.direction == div_style::Direction::Rtl)
                    })??;
                let to = if up || right {
                    RangeMove::Step { up: !reversed }
                } else if down || left {
                    RangeMove::Step { up: reversed }
                } else if is(33, "PageUp") {
                    RangeMove::Page { up: true }
                } else if is(34, "PageDown") {
                    RangeMove::Page { up: false }
                } else if is(36, "Home") {
                    RangeMove::End { up: false }
                } else if is(35, "End") {
                    RangeMove::End { up: true }
                } else {
                    return Ok(false);
                };
                if self.with_engine(|engine| engine.is_effectively_disabled(target))?? {
                    return Ok(false);
                }
                if self.with_engine_mut(|engine| engine.move_range(target, to))? {
                    self.notify_control_activation(target)?;
                }
                Ok(true)
            }
            Some(FormControlRole::DateInput) if opens => {
                if self.with_engine(|engine| engine.is_changeable(target))?? {
                    self.open_picker(target)?;
                }
                Ok(true)
            }
            Some(FormControlRole::TextInput) if (up || down) && !command && !alt => {
                if self.with_engine(|engine| engine.input_kind(target))?? != Some("number")
                    || !self.with_engine(|engine| engine.is_changeable(target))??
                {
                    return Ok(false);
                }
                if self.step_number(target, up)? {
                    self.notify_control_activation(target)?;
                }
                Ok(true)
            }
            _ => Ok(false),
        }
    }

    /// Step a number field for the user. What the step made is reported at
    /// once, so leaving the field reports nothing more.
    fn step_number(&self, field: NodeHandle, up: bool) -> Result<bool, Error> {
        self.with_engine_mut(|engine| {
            let changed = engine.step_field(field, if up { 1 } else { -1 }, true)?;
            if changed {
                engine.commit_text_edit(field)?;
            }
            Ok(changed)
        })
    }

    /// The default of a keypress in a native control: `text` is what it
    /// types, or nothing for Enter. Returns whether it has one.
    pub(crate) fn native_control_keypress(
        &self,
        target: NodeHandle,
        code: i32,
        text: Option<&str>,
    ) -> Result<bool, Error> {
        if !self.target_is_live(target)? {
            return Ok(false);
        }
        let (enter, space) = (code == 13, code == 32);
        match self.role_of(target)? {
            Some(FormControlRole::Select) => {
                if self.with_engine(|engine| engine.is_effectively_disabled(target))?? {
                    return Ok(false);
                }
                let letter = text.and_then(|text| text.chars().next());
                if self.with_engine(|engine| engine.is_list_box(target))? {
                    if let Some(letter) = letter.filter(|_| !space) {
                        self.list_box_letter(target, letter)?;
                    }
                    return Ok(!enter);
                }
                let typing = self.inner.native_popups.typeahead.borrow().is_typing();
                if enter || space && !typing {
                    self.open_select(target)?;
                } else if let Some(letter) = letter {
                    let (rows, at) = self.with_engine(|engine| {
                        Ok::<_, div_engine::EngineError>((
                            engine.select_rows(target)?,
                            engine.selected_indices(target)?.first().copied(),
                        ))
                    })??;
                    let found = self
                        .inner
                        .native_popups
                        .typeahead
                        .borrow_mut()
                        .find(letter, &rows, at);
                    if let Some(found) = found {
                        self.choose_as_user(target, &[found])?;
                    }
                }
                Ok(true)
            }
            Some(FormControlRole::DateInput) if space => {
                if self.with_engine(|engine| engine.is_changeable(target))?? {
                    self.open_picker(target)?;
                }
                Ok(true)
            }
            Some(FormControlRole::ColorInput | FormControlRole::FileInput) if enter || space => {
                self.click_with_key(target)?;
                Ok(true)
            }
            _ => Ok(false),
        }
    }

    /// The default of a main button's mousedown: a drop-down opens its list,
    /// a list box chooses, and a number field's arrows step. Returns whether
    /// a control took the press, which then drags nothing.
    pub(crate) fn press_native_control(
        &self,
        target: NodeHandle,
        (x, y): (f32, f32),
        modifiers: Modifiers,
    ) -> Result<bool, Error> {
        if !self.target_is_live(target)? {
            return Ok(false);
        }
        self.press_search_cancel(target, (x, y))?;
        self.press_list_indicator(target, (x, y))?;
        let control = self.with_engine(|engine| {
            let mut node = Some(target);
            while let Some(current) = node {
                match engine.element_tag(current)? {
                    ElementTag::Option | ElementTag::OptGroup => node = engine.parent(current)?,
                    ElementTag::Select => return Ok(Some(current)),
                    _ => break,
                }
            }
            Ok::<_, div_engine::EngineError>(None)
        })??;
        if let Some(select) = control {
            if self.with_engine(|engine| engine.is_effectively_disabled(select))?? {
                return Ok(false);
            }
            if self.with_engine(|engine| engine.is_list_box(select))? {
                self.press_list_box(select, y, modifiers)?;
            } else if !self.closed_by_this_press(select) {
                self.open_select(select)?;
            }
            return Ok(true);
        }
        let half = self.with_engine_mut(|engine| engine.spin_button_at(target, x, y))?;
        if let Some(up) = half {
            if self.with_engine(|engine| engine.is_changeable(target))?? {
                let changed = self.step_number(target, up)?;
                self.inner
                    .native_popups
                    .spinning
                    .set(Some((target, changed)));
                let due = self.get_time()? + SPIN_DELAY_MS;
                self.inner.native_popups.spin_repeat.set(Some((up, due)));
                self.with_engine_mut(|engine| engine.press_spin_button(target, Some(up)))?;
                if changed {
                    self.dispatch_to(target, &Event::keyboard("input", 0, None, Modifiers::NONE))?;
                }
                return Ok(true);
            }
        }
        Ok(false)
    }

    /// Whether a number field's arrow is held down, which steps again.
    #[cfg_attr(
        not(any(
            all(feature = "linux", target_os = "linux"),
            all(feature = "macos", target_os = "macos"),
            all(feature = "windows", target_os = "windows")
        )),
        allow(dead_code)
    )]
    pub(crate) fn is_spinning(&self) -> bool {
        self.inner.native_popups.spin_repeat.get().is_some()
    }

    /// Step again a number field whose arrow is held down: 250ms after the
    /// press, then every 50ms, each step with its `input`, as pinned Windows
    /// Chromium 147 does (form-extras-v1, `number`).
    pub(crate) fn repeat_spin(&self, time_ms: f64) -> Result<(), Error> {
        let popups = &self.inner.native_popups;
        let (Some((field, changed)), Some((up, mut due))) =
            (popups.spinning.get(), popups.spin_repeat.get())
        else {
            return Ok(());
        };
        let mut changed_now = changed;
        // A late frame takes at most a few steps, not a burst.
        let mut steps = 0;
        while time_ms >= due && steps < 4 {
            if !self.target_is_live(field)? {
                popups.spin_repeat.set(None);
                return Ok(());
            }
            due += SPIN_PERIOD_MS;
            steps += 1;
            if self.step_number(field, up)? {
                changed_now = true;
                self.dispatch_to(field, &Event::keyboard("input", 0, None, Modifiers::NONE))?;
            }
        }
        if time_ms >= due {
            due = time_ms + SPIN_PERIOD_MS;
        }
        if popups.spinning.get().is_some() {
            popups.spinning.set(Some((field, changed_now)));
            popups.spin_repeat.set(Some((up, due)));
        }
        Ok(())
    }

    /// The main button came up: what a press changed is final.
    pub(crate) fn release_native_control(&self) -> Result<(), Error> {
        self.inner.native_popups.spin_repeat.set(None);
        if let Some((field, changed)) = self.inner.native_popups.spinning.take() {
            if self.target_is_live(field)? {
                self.with_engine_mut(|engine| engine.press_spin_button(field, None))?;
            }
            if changed && self.target_is_live(field)? {
                self.dispatch_to(field, &Event::keyboard("change", 0, None, Modifiers::NONE))?;
            }
        }
        self.release_list_box()
    }
}
