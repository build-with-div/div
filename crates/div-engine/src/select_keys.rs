//! The keyboard of a drop-down select whose list is closed.
//!
//! HTML section 4.10.7 leaves the keys to the browser. What each one does was
//! recorded from Chromium 147 (`tests/fidelity/fixtures/select-v1`).

use std::time::{Duration, Instant};

use div_dom::FormControlRole;
use div_layout::browser_control::is_list_box;

use crate::{ControlAdjustment, Engine, EngineError, NodeHandle};

/// The options a page key passes.
const PAGE: usize = 3;
/// How long typed characters belong together. The record puts the limit
/// between 0.72 and 1.17 seconds.
const TYPING: Duration = Duration::from_secs(1);

impl Engine {
    /// The place of a select's first chosen option in its list of options,
    /// the DOM's `selectedIndex` with `None` for -1.
    pub fn selected_index(&self, select: NodeHandle) -> Result<Option<usize>, EngineError> {
        self.resolve(select)?;
        if self.controls.get(&select.index).map(|control| control.role)
            != Some(FormControlRole::Select)
        {
            return Err(EngineError::NotAControl);
        }
        let Some(&chosen) = self.chosen_options(select)?.first() else {
            return Ok(None);
        };
        let options = self.list_of_options(select)?;
        Ok(options.iter().position(|option| *option == chosen))
    }

    /// Whether `handle` is a control that takes the focus: not an option, a
    /// group or a gauge (select-v1, `focus`).
    pub(crate) fn is_field_or_button(&self, handle: NodeHandle) -> bool {
        self.controls.get(&handle.index).is_some_and(|control| {
            !matches!(
                control.role,
                FormControlRole::Option
                    | FormControlRole::OptGroup
                    | FormControlRole::Meter
                    | FormControlRole::Progress
                    | FormControlRole::Fieldset
                    | FormControlRole::Legend
            )
        })
    }

    /// The text an option shows: its `label`, else its content with
    /// "ASCII whitespace stripped and collapsed" (HTML section 4.10.10).
    pub(crate) fn option_text(&self, option: NodeHandle) -> Result<String, EngineError> {
        if let Some(label) = self.attribute(option, "label")? {
            if !label.is_empty() {
                return Ok(label.to_owned());
            }
        }
        let text = self.text_content(option)?;
        Ok(text.split_ascii_whitespace().collect::<Vec<_>>().join(" "))
    }

    /// Make `option` the only chosen one of `select`. The result says whether
    /// it wasn't before.
    pub(crate) fn choose_option(
        &mut self,
        select: NodeHandle,
        option: NodeHandle,
    ) -> Result<bool, EngineError> {
        if self.chosen_options(select)? == [option] {
            return Ok(false);
        }
        for other in self.list_of_options(select)? {
            let chosen = other == option;
            let Some(control) = self.controls.get_mut(&other.index) else {
                continue;
            };
            if control.selected != chosen {
                control.selected = chosen;
                self.sync_bool_attribute(other, "selected", chosen);
            }
        }
        let value = self.option_value(option)?;
        self.set_control_value(select, value)?;
        // Another option with the same value draws another text.
        self.mark_dirty(div_style::InvalidationClass::Intrinsic);
        Ok(true)
    }

    /// Choose the option that an arrow or page key, Home or End leads to.
    pub(crate) fn step_select(
        &mut self,
        select: NodeHandle,
        adjustment: ControlAdjustment,
    ) -> Result<bool, EngineError> {
        let options = self.list_of_options(select)?;
        let current = self.selected_index(select)?;
        let list_box = is_list_box(&self.document, self.resolve(select)?);
        let page = if list_box { 1 } else { PAGE };
        let (forward, distance) = match adjustment {
            ControlAdjustment::Previous => (false, 1),
            ControlAdjustment::Next => (true, 1),
            ControlAdjustment::PageBackward => (false, page),
            ControlAdjustment::PageForward => (true, page),
            ControlAdjustment::Minimum => (false, usize::MAX),
            ControlAdjustment::Maximum => (true, usize::MAX),
        };
        // From the nearest option on: the first that is far enough, else the
        // last there is. Disabled ones are passed.
        let ahead: Vec<usize> = match (forward, current) {
            (true, Some(current)) => (current + 1..options.len()).collect(),
            (true, None) => (0..options.len()).collect(),
            (false, Some(current)) => (0..current).rev().collect(),
            (false, None) => Vec::new(),
        };
        let mut target = None;
        for index in ahead {
            if self.is_effectively_disabled(options[index])? {
                continue;
            }
            target = Some(options[index]);
            if current.map_or(index + 1, |current| index.abs_diff(current)) >= distance {
                break;
            }
        }
        target.map_or(Ok(false), |option| self.choose_option(select, option))
    }

    /// Whether characters typed at `now` go on with a name that is being
    /// typed, so that a space is one of them.
    pub fn types_in_select(&self, select: NodeHandle, now: Instant) -> bool {
        self.controls.get(&select.index).is_some_and(
            |control| matches!(&control.typed, Some((_, at)) if now.duration_since(*at) < TYPING),
        )
    }

    /// Choose an option by typing the start of its text at `now`. The same
    /// character again goes to the next option that starts with it. The
    /// result says whether another option is chosen.
    pub fn type_in_select(
        &mut self,
        select: NodeHandle,
        character: char,
        now: Instant,
    ) -> Result<bool, EngineError> {
        let current = self.selected_index(select)?;
        let goes_on = self.types_in_select(select, now);
        let control = self
            .controls
            .get_mut(&select.index)
            .ok_or(EngineError::NotAControl)?;
        let mut typed = match control.typed.take() {
            Some((typed, _)) if goes_on => typed,
            _ => String::new(),
        };
        typed.extend(character.to_lowercase());
        control.typed = Some((typed.clone(), now));
        let first = typed.chars().next().unwrap_or(character);
        let repeats = typed.chars().all(|other| other == first);
        if repeats {
            typed = first.to_string();
        }
        let options = self.list_of_options(select)?;
        let start = current.map_or(0, |current| current + usize::from(repeats));
        for step in 0..options.len() {
            let option = options[(start + step) % options.len()];
            if !self.is_effectively_disabled(option)?
                && self.option_text(option)?.to_lowercase().starts_with(&typed)
            {
                return self.choose_option(select, option);
            }
        }
        Ok(false)
    }
}
