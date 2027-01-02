//! Date and time fields under the browser's own style: which parts one shows,
//! and what the keyboard and the pointer do to them. The rules themselves are
//! in `div_dom::DateField`.

use std::time::{Instant, SystemTime, UNIX_EPOCH};

use div_dom::{
    ControlPart, ControlPicker, DateField, DateKey, DateKind, DateSteps, FormControlRole,
};
use div_layout::date_control::{part_width, PART_PADDING};
use div_text::FontDescription;

use crate::form_validation::{civil, to_number};
use crate::{Engine, EngineError, NodeHandle};

/// What a field shows while it is edited.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct DateEdit {
    field: DateField,
    /// The value that goes with it, empty for a date that doesn't exist.
    value: String,
}

/// Now in UTC, in seconds since 1970.
pub(crate) fn utc_time() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |time| time.as_secs() as i64)
}

impl Engine {
    /// The kind of a date or time field whose parts the engine edits.
    pub(crate) fn date_kind(&self, handle: NodeHandle) -> Option<DateKind> {
        (self.browser_defaults()
            && self.controls.get(&handle.index)?.role == FormControlRole::DateInput)
            .then(|| self.attribute(handle, "type").ok().flatten())
            .flatten()
            .and_then(DateKind::from_type)
    }

    /// The parts a date or time field shows, or `None` for another control.
    pub fn date_field(&self, handle: NodeHandle) -> Result<Option<DateField>, EngineError> {
        let Some(kind) = self.date_kind(handle) else {
            return Ok(None);
        };
        let (step, base) = self.date_grid(handle)?;
        let control = &self.controls[&handle.index];
        let type_name = self.input_type(handle)?.unwrap_or_default();
        let value = to_number(type_name, &control.value)
            .map(|_| control.value.as_str())
            .unwrap_or_default();
        let mut field = DateField::new(kind, value, step, base);
        if let Some(edit) = &control.date_edit {
            let units =
                |field: &DateField| field.parts.iter().map(|part| part.unit).collect::<Vec<_>>();
            if !control.date_outdated && edit.value == value && units(&edit.field) == units(&field)
            {
                return Ok(Some(edit.field.clone()));
            }
            field.keep_place(&edit.field);
        }
        Ok(Some(field))
    }

    /// `step` and the time of day its steps start from, in milliseconds.
    fn date_grid(&self, handle: NodeHandle) -> Result<(u64, u64), EngineError> {
        let type_name = self.input_type(handle)?.unwrap_or_default();
        let (_, _, base, step) = self.scale_limits(handle, type_name)?;
        let timed = matches!(type_name, "time" | "datetime-local");
        let milliseconds = |seconds: f64| (seconds * 1000.0).round() as u64;
        let step = step.filter(|_| timed).map_or(60_000, milliseconds);
        let base = if timed {
            milliseconds(base.rem_euclid(86400.0))
        } else {
            0
        };
        Ok((step, base))
    }

    fn date_steps(&self, handle: NodeHandle) -> Result<DateSteps, EngineError> {
        let type_name = self.input_type(handle)?.unwrap_or_default();
        let (step, base) = self.date_grid(handle)?;
        // `min` and `max` start with their year.
        let year = |name| {
            Ok::<_, EngineError>(self.attribute(handle, name)?.and_then(|limit| {
                to_number(type_name, limit)?;
                limit.split('-').next()?.parse().ok()
            }))
        };
        Ok(DateSteps {
            step,
            base,
            first_year: year("min")?,
            last_year: year("max")?,
            this_year: civil((self.local_time)().div_euclid(86400)).0 as u32,
            now: Instant::now(),
        })
    }

    /// Where the engine reads the time on the computer's own clock, in
    /// seconds since 1970. An empty year starts from that clock's year, as in
    /// Chromium. Without this call the clock is UTC's.
    pub fn set_local_time(&mut self, local_time: fn() -> i64) {
        self.local_time = local_time;
    }

    /// Whether a part of the field can be changed.
    fn can_edit_date(&self, handle: NodeHandle) -> Result<bool, EngineError> {
        Ok(!self.is_effectively_disabled(handle)? && self.attribute(handle, "readonly")?.is_none())
    }

    fn show_date_edit(&mut self, handle: NodeHandle, field: DateField, value: String) {
        if let Some(control) = self.controls.get_mut(&handle.index) {
            control.date_edit = Some(DateEdit { field, value });
            control.date_outdated = false;
        }
        self.mark_dirty(div_style::InvalidationClass::Intrinsic);
    }

    /// A key in a date or time field. `None` where the field has no use for
    /// it, else whether its value has changed.
    pub fn press_date_key(
        &mut self,
        handle: NodeHandle,
        key: DateKey,
    ) -> Result<Option<bool>, EngineError> {
        let Some(mut field) = self.date_field(handle)? else {
            return Ok(None);
        };
        if !matches!(key, DateKey::Previous | DateKey::Next) && !self.can_edit_date(handle)? {
            return Ok(Some(false));
        }
        let shown = field.clone();
        field.press(key, &self.date_steps(handle)?);
        if field.shows_the_same(&shown) {
            // The value stays as it was written: `13:45:07.5` for one.
            self.keep_date_place(handle, field)?;
            return Ok(Some(false));
        }
        let type_name = self.input_type(handle)?.unwrap_or_default();
        let mut value = field.value();
        if to_number(type_name, &value).is_none() {
            value.clear();
        }
        let before = self.controls[&handle.index].value.clone();
        // An invalid authored value shows as no value.
        let changed =
            value != before && !(value.is_empty() && to_number(type_name, &before).is_none());
        if changed {
            self.set_control_value(handle, value.clone())?;
            if let Some(control) = self.controls.get_mut(&handle.index) {
                control.user_edited = true;
            }
        }
        self.show_date_edit(handle, field, value);
        Ok(Some(changed))
    }

    /// Move to the next or previous part of the focused field, as Tab does.
    /// `false` where the focus has to leave it.
    pub fn move_in_date_field(
        &mut self,
        handle: NodeHandle,
        forward: bool,
    ) -> Result<bool, EngineError> {
        let Some(mut field) = self.date_field(handle)? else {
            return Ok(false);
        };
        let moved = field.go(forward);
        if moved {
            self.keep_date_place(handle, field)?;
        }
        Ok(moved)
    }

    /// Start at the first or the last part of a field that gets the focus.
    pub fn enter_date_field(&mut self, handle: NodeHandle, last: bool) -> Result<(), EngineError> {
        if let Some(mut field) = self.date_field(handle)? {
            if last {
                field.go_to_last();
            } else {
                field.go_to(None);
            }
            self.keep_date_place(handle, field)?;
        }
        Ok(())
    }

    fn keep_date_place(&mut self, handle: NodeHandle, field: DateField) -> Result<(), EngineError> {
        let mut value = field.value();
        let type_name = self.input_type(handle)?.unwrap_or_default();
        if to_number(type_name, &value).is_none() {
            value.clear();
        }
        self.show_date_edit(handle, field, value);
        Ok(())
    }

    /// The primary button went down at `x` in a date or time field. The part
    /// there is edited next, or the first one.
    pub(crate) fn press_date_field(
        &mut self,
        handle: NodeHandle,
        x: f32,
    ) -> Result<bool, EngineError> {
        let Some(mut field) = self.date_field(handle)? else {
            return Ok(false);
        };
        if self.is_effectively_disabled(handle)? {
            return Ok(false);
        }
        let node = self.resolve(handle)?;
        let Some(bounds) = self.client_rects(handle)?.first().copied() else {
            return Ok(false);
        };
        let style = self.document.node(node).computed_style().clone();
        let font = self
            .document
            .resolve_font(FontDescription::from_computed_style(&style));
        let mut left = bounds.x
            + style.border_left_width as f32
            + if style.padding_left.is_fixed() {
                style.padding_left.value()
            } else {
                0.0
            };
        let hit = field.parts.iter().position(|part| {
            let mut width = part_width(&font, &part.shown());
            if part.unit.is_some() {
                width += self.document.zoomed(2.0 * PART_PADDING);
            }
            left += width;
            part.unit.is_some() && (left - width..left).contains(&x)
        });
        field.go_to(hit);
        self.keep_date_place(handle, field)?;
        Ok(true)
    }

    /// What the painter shows of a field, and the button at its end.
    pub(crate) fn date_control_parts(
        &self,
        handle: NodeHandle,
    ) -> Result<(Vec<ControlPart>, Option<ControlPicker>), EngineError> {
        let Some(field) = self.date_field(handle)? else {
            return Ok((Vec::new(), None));
        };
        let current = (self.focused_in_window() == Some(handle)).then(|| field.current_part());
        let parts = field
            .parts
            .iter()
            .enumerate()
            .map(|(index, part)| ControlPart {
                text: part.shown(),
                editable: part.unit.is_some(),
                current: current == Some(index),
            })
            .collect();
        // Where nothing can be chosen there is no button.
        let picker = self
            .can_edit_date(handle)?
            .then(|| self.date_picker(handle))
            .flatten();
        Ok((parts, picker))
    }

    pub(crate) fn date_picker(&self, handle: NodeHandle) -> Option<ControlPicker> {
        self.date_kind(handle).map(|kind| match kind {
            DateKind::Time => ControlPicker::Clock,
            _ => ControlPicker::Calendar,
        })
    }

    /// The parts of a field as the painter has them.
    #[doc(hidden)]
    pub fn shown_date_parts(&self, handle: NodeHandle) -> Result<Vec<ControlPart>, EngineError> {
        let node = self.resolve(handle)?;
        let control = self.document.node(node).browser_control.as_ref();
        Ok(control.map_or_else(Vec::new, |control| control.parts.clone()))
    }
}
