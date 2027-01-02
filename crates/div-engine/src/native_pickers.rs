//! Choosing a value in a native control: the options of a select, the steps
//! of a number, range or date field, a colour, and the control whose picker
//! is open.
//!
//! HTML sections 4.10.5.4 (`stepUp`, `stepDown`), 4.10.5.1.13 (ranges) and
//! 4.10.7 (selects). What the sections leave open is recorded in
//! `tests/fidelity/fixtures/native-popups-v1`.

use std::path::PathBuf;

use div_dom::{ElementTag, FormControlRole};
use div_layout::browser_control::is_list_box;
use div_style::{Color, Display};

use crate::form_validation::{civil, days_since_1970, first_week, to_number};
use crate::{Engine, EngineError, NodeHandle};

/// A row of the list a select shows.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SelectRow {
    /// The `option`, or the `optgroup` whose label this is.
    pub node: NodeHandle,
    /// The text of the row.
    pub label: String,
    /// Where the option is in the select's list of options. `None` for the
    /// label of a group and for a line between options.
    pub index: Option<usize>,
    /// Whether the option can't be chosen.
    pub disabled: bool,
    /// Whether the option belongs to a group.
    pub grouped: bool,
    /// Whether this is an `hr` between options.
    pub separator: bool,
    /// Whether the row is rendered.
    pub shown: bool,
}

/// How the keyboard moves a range (HTML leaves it to the browser).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RangeMove {
    /// One step up or down.
    Step { up: bool },
    /// A tenth of the range, or a step where that is more.
    Page { up: bool },
    /// The largest or the smallest value.
    End { up: bool },
}

/// The allowed values of a field that has numbers.
struct Steps {
    kind: &'static str,
    min: Option<f64>,
    max: Option<f64>,
    base: f64,
    /// `None` for `step="any"`.
    step: Option<f64>,
}

impl Steps {
    fn at_or_below(&self, value: f64) -> f64 {
        self.aligned(value, |steps| (steps + 1e-9).floor())
    }

    fn at_or_above(&self, value: f64) -> f64 {
        self.aligned(value, |steps| (steps - 1e-9).ceil())
    }

    fn aligned(&self, value: f64, round: impl Fn(f64) -> f64) -> f64 {
        match self.step {
            Some(step) => self.base + round((value - self.base) / step) * step,
            None => value,
        }
    }

    /// The allowed value nearest to `value`, the higher of two that are as
    /// near. `None` without limits.
    fn nearest(&self, value: f64) -> Option<f64> {
        let (min, max) = (self.min?, self.max?);
        let (least, most) = self.ends();
        let nearest = self.aligned(value.clamp(min, max), |steps| (steps + 0.5 + 1e-9).floor());
        Some(nearest.clamp(least?, most?.max(least?)))
    }

    /// The smallest and largest allowed values.
    fn ends(&self) -> (Option<f64>, Option<f64>) {
        (
            self.min.map(|min| self.at_or_above(min)),
            self.max.map(|max| self.at_or_below(max)),
        )
    }

    /// HTML's `stepUp` and `stepDown` from step 5 on: `count` steps from
    /// `from`, or `None` where the value stays.
    fn stepped(&self, from: f64, count: f64) -> Option<f64> {
        let (least, most) = self.ends();
        if let (Some(least), Some(most)) = (least, most) {
            if least > most {
                return None;
            }
        }
        let step = self.step.unwrap_or(1.0);
        let up = count > 0.0;
        let nearest = if up {
            self.at_or_above(from)
        } else {
            self.at_or_below(from)
        };
        let mut value = if self.step.is_some() && (nearest - from).abs() > 1e-9 * step {
            nearest + (count - count.signum()) * step
        } else {
            self.aligned(from + count * step, f64::round)
        };
        if let Some(least) = least.filter(|least| value < *least) {
            value = least;
        }
        if let Some(most) = most.filter(|most| value > *most) {
            value = most;
        }
        let backwards = if up { value < from } else { value > from };
        (!backwards && value != from).then_some(value)
    }
}

/// `value` as the text a field of the type `kind` has for it: the inverse of
/// `to_number`.
pub(crate) fn number_text(kind: &str, value: f64) -> Option<String> {
    let date = |days: i64| {
        let (year, month, day) = civil(days);
        let last = (275_760, 9, 13);
        (year >= 1 && (year, month, day) <= last).then(|| format!("{year:04}-{month:02}-{day:02}"))
    };
    let time = |seconds: f64| {
        let milliseconds = (seconds * 1000.0).round() as i64;
        let (whole, rest) = (milliseconds / 1000, milliseconds % 1000);
        let mut text = format!("{:02}:{:02}", whole / 3600, whole / 60 % 60);
        if whole % 60 != 0 || rest != 0 {
            text.push_str(&format!(":{:02}", whole % 60));
        }
        if rest != 0 {
            text.push_str(format!(".{rest:03}").trim_end_matches('0'));
        }
        text
    };
    match kind {
        "date" => date(value.floor() as i64),
        "month" => {
            let months = value.floor() as i64;
            let year = 1970 + months.div_euclid(12);
            (year >= 1).then(|| format!("{year:04}-{:02}", months.rem_euclid(12) + 1))
        }
        "week" => {
            let weeks = value.floor() as i64;
            // A week belongs to the year of its Thursday.
            let (year, _, _) = civil(weeks.saturating_mul(7));
            (year >= 1).then(|| format!("{year:04}-W{:02}", weeks - first_week(year) + 1))
        }
        "time" => (0.0..86400.0).contains(&value).then(|| time(value)),
        "datetime-local" => {
            let days = (value / 86400.0).floor();
            Some(format!(
                "{}T{}",
                date(days as i64)?,
                time(value - days * 86400.0)
            ))
        }
        _ => {
            // Without the digits that only binary fractions have.
            let rounded = (value * 1e10).round() / 1e10;
            value
                .is_finite()
                .then(|| format!("{}", if rounded == 0.0 { 0.0 } else { rounded }))
        }
    }
}

impl Engine {
    /// Whether `handle` is a select that shows one option and opens a list.
    pub fn is_drop_down(&self, handle: NodeHandle) -> bool {
        self.is_select(handle, false)
    }

    /// Whether `handle` is a select that shows its options as a list.
    pub fn is_list_box(&self, handle: NodeHandle) -> bool {
        self.is_select(handle, true)
    }

    fn is_select(&self, handle: NodeHandle, list: bool) -> bool {
        self.resolve(handle).is_ok_and(|node| {
            self.document.node(node).form_control == Some(FormControlRole::Select)
                && is_list_box(&self.document, node) == list
        })
    }

    /// The rows of a select's list, without the ones that aren't rendered.
    pub fn select_rows(&self, select: NodeHandle) -> Result<Vec<SelectRow>, EngineError> {
        let mut rows = self.select_items(select)?;
        rows.retain(|row| row.shown);
        Ok(rows)
    }

    /// Every row of a select's list, also the ones that aren't rendered. An
    /// open list counts its places in these.
    pub fn select_items(&self, select: NodeHandle) -> Result<Vec<SelectRow>, EngineError> {
        let mut rows = Vec::new();
        let mut count = 0;
        for child in self.children(select)? {
            let shown = self.is_shown_row(child)?;
            if self.document.node(self.resolve(child)?).local_name() == Some("hr") {
                rows.push(SelectRow {
                    node: child,
                    label: String::new(),
                    index: None,
                    disabled: true,
                    grouped: false,
                    separator: true,
                    shown,
                });
                continue;
            }
            match self.element_tag(child)? {
                ElementTag::Option => {
                    rows.push(self.option_row(child, false, shown, &mut count)?);
                }
                ElementTag::OptGroup => {
                    rows.push(SelectRow {
                        node: child,
                        label: self
                            .attribute(child, "label")?
                            .unwrap_or_default()
                            .to_owned(),
                        index: None,
                        disabled: true,
                        grouped: false,
                        separator: false,
                        shown,
                    });
                    for option in self.children(child)? {
                        if self.element_tag(option)? == ElementTag::Option {
                            // Nothing in a group that isn't rendered is.
                            let shown = shown && self.is_shown_row(option)?;
                            rows.push(self.option_row(option, true, shown, &mut count)?);
                        }
                    }
                }
                _ => {}
            }
        }
        Ok(rows)
    }

    fn option_row(
        &self,
        option: NodeHandle,
        grouped: bool,
        shown: bool,
        count: &mut usize,
    ) -> Result<SelectRow, EngineError> {
        let index = *count;
        *count += 1;
        Ok(SelectRow {
            node: option,
            label: self.option_text(option)?,
            index: Some(index),
            disabled: self.is_effectively_disabled(option)?,
            grouped,
            separator: false,
            shown,
        })
    }

    fn is_shown_row(&self, node: NodeHandle) -> Result<bool, EngineError> {
        let id = self.resolve(node)?;
        Ok(self.document.node(id).computed_style().display != Display::None)
    }

    /// The options of a select that are chosen, by their place in its list.
    pub fn selected_indices(&self, select: NodeHandle) -> Result<Vec<usize>, EngineError> {
        let options = self.list_of_options(select)?;
        let chosen = self.chosen_options(select)?;
        Ok((0..options.len())
            .filter(|index| chosen.contains(&options[*index]))
            .collect())
    }

    /// Choose exactly the options at `chosen` in a select's list, as a program
    /// does: no event follows. Returns whether that changed anything.
    pub fn choose_options(
        &mut self,
        select: NodeHandle,
        chosen: &[usize],
    ) -> Result<bool, EngineError> {
        let before = self.selected_indices(select)?;
        let options = self.list_of_options(select)?;
        let mut value = String::new();
        for (index, &option) in options.iter().enumerate() {
            let selected = chosen.contains(&index);
            if selected && value.is_empty() {
                value = self.option_value(option)?;
            }
            if self.controls[&option.index].selected != selected {
                if let Some(control) = self.controls.get_mut(&option.index) {
                    control.selected = selected;
                }
                self.sync_bool_attribute(option, "selected", selected);
            }
        }
        self.set_control_value(select, value)?;
        if let Some(control) = self.controls.get_mut(&select.index) {
            control.settled_option = None;
        }
        self.note_selector_state_change();
        self.mark_dirty(div_style::InvalidationClass::Paint);
        Ok(self.selected_indices(select)? != before)
    }

    /// Choose the option whose value is `value`, or none, as setting a
    /// select's `value` does.
    pub fn choose_option_value(
        &mut self,
        select: NodeHandle,
        value: &str,
    ) -> Result<(), EngineError> {
        let options = self.list_of_options(select)?;
        if options.is_empty() {
            // A select that gets its value before its options keeps it.
            return self.set_control_value(select, value);
        }
        let mut found = None;
        for (index, option) in options.into_iter().enumerate() {
            if found.is_none() && self.option_value(option)? == value {
                found = Some(index);
            }
        }
        self.choose_options(select, found.as_slice()).map(|_| ())
    }

    /// The option whose row is at a point of a list box, or the nearest one
    /// above or below when the point is outside.
    pub fn list_box_option_at(
        &mut self,
        select: NodeHandle,
        y: f32,
    ) -> Result<Option<usize>, EngineError> {
        let rows = self.select_rows(select)?;
        let mut last = None;
        for row in rows.iter().filter(|row| !row.disabled) {
            let Some(index) = row.index else { continue };
            let Some(bounds) = self.client_rects(row.node)?.first().copied() else {
                continue;
            };
            if y < bounds.y {
                return Ok(last.or(Some(index)));
            }
            last = Some(index);
            if y < bounds.y + bounds.height {
                break;
            }
        }
        Ok(last)
    }

    /// Record whether the picker of `handle` is open, which `:open` and
    /// assistive technology read.
    pub fn set_picker_open(&mut self, handle: NodeHandle, open: bool) -> Result<(), EngineError> {
        self.resolve(handle)?;
        if let Some(control) = self.controls.get_mut(&handle.index) {
            if control.open != open {
                control.open = open;
                self.note_selector_state_change();
                self.mark_dirty(div_style::InvalidationClass::Paint);
            }
        }
        Ok(())
    }

    /// Whether the picker of a select or an input is open.
    pub(crate) fn is_picker_open(&self, handle: NodeHandle) -> bool {
        self.controls.get(&handle.index).is_some_and(|control| {
            control.open
                && !matches!(
                    control.role,
                    FormControlRole::Option | FormControlRole::OptGroup
                )
        })
    }

    /// Whether the user can change an input: it is neither disabled nor
    /// read-only.
    pub fn is_changeable(&self, handle: NodeHandle) -> Result<bool, EngineError> {
        Ok(!self.is_effectively_disabled(handle)?
            && (self.attribute(handle, "readonly")?.is_none()
                || matches!(
                    self.input_type(handle)?,
                    None | Some("color" | "range" | "file" | "checkbox" | "radio")
                )))
    }

    /// The type of an input, as HTML names it. `None` for other elements.
    pub fn input_kind(&self, handle: NodeHandle) -> Result<Option<&'static str>, EngineError> {
        self.input_type(handle)
    }

    fn steps(&self, handle: NodeHandle) -> Result<Option<Steps>, EngineError> {
        Ok(match self.input_type(handle)? {
            Some("range") => {
                let (min, max, base, step) = self.scale_limits(handle, "number")?;
                let min = min.unwrap_or(0.0);
                Some(Steps {
                    kind: "range",
                    min: Some(min),
                    max: Some(max.unwrap_or(100.0).max(min)),
                    base,
                    step,
                })
            }
            Some(kind @ ("number" | "date" | "month" | "week" | "time" | "datetime-local")) => {
                let (min, max, base, step) = self.scale_limits(handle, kind)?;
                Some(Steps {
                    kind,
                    min,
                    max,
                    base,
                    step,
                })
            }
            _ => None,
        })
    }

    /// Where the steps of a field start and how far they go, in its numbers.
    pub fn field_steps(&self, handle: NodeHandle) -> Result<(f64, Option<f64>), EngineError> {
        Ok(self
            .steps(handle)?
            .map_or((0.0, None), |steps| (steps.base, steps.step)))
    }

    /// Whether an element's used colour scheme is dark.
    pub fn is_dark(&self, handle: NodeHandle) -> Result<bool, EngineError> {
        let scheme = self.computed_style(handle)?.color_scheme;
        Ok(scheme.is_dark(self.prefers_dark_boxes()))
    }

    /// How many rows a list box shows (HTML's display size).
    pub fn list_box_rows(&self, select: NodeHandle) -> Result<u32, EngineError> {
        Ok(div_layout::browser_control::display_size(
            &self.document,
            self.resolve(select)?,
        ))
    }

    /// Scroll a list box, and nothing around it, until an option is in sight.
    pub fn reveal_list_option(
        &mut self,
        select: NodeHandle,
        index: usize,
    ) -> Result<(), EngineError> {
        let Some(option) = self.list_of_options(select)?.get(index).copied() else {
            return Ok(());
        };
        let rect = |rects: Vec<div_compositor::SceneRect>| rects.first().copied();
        let (Some(row), Some(list)) = (
            rect(self.client_rects(option)?),
            rect(self.client_rects(select)?),
        ) else {
            return Ok(());
        };
        let style = self.computed_style(select)?;
        let top = list.y + style.border_top_width as f32;
        let bottom = list.y + list.height - style.border_bottom_width as f32;
        let hidden = if row.y < top {
            row.y - top
        } else if row.y + row.height > bottom {
            row.y + row.height - bottom
        } else {
            return Ok(());
        };
        let (x, y) = self.scroll_offset(select)?;
        self.scroll_to(select, x, y + f64::from(hidden))
    }

    /// Whether `x` in the viewport is over the button that opens the picker
    /// of a date or time field.
    pub fn is_on_picker_button(&mut self, handle: NodeHandle, x: f32) -> Result<bool, EngineError> {
        let Some(picker) = self.date_picker(handle) else {
            return Ok(false);
        };
        let Some(right) = self.content_right(handle)? else {
            return Ok(false);
        };
        let node = self.resolve(handle)?;
        let (side, around) = div_layout::date_control::picker_size(&self.document, node, picker);
        let width = self.css_px(f64::from(side + 2.0 * around)) as f32;
        Ok((right - width..right).contains(&x))
    }

    /// Which half of a number field's spin button is at a point: `true` for
    /// the upper one, which goes up.
    pub fn spin_button_at(
        &mut self,
        handle: NodeHandle,
        x: f32,
        y: f32,
    ) -> Result<Option<bool>, EngineError> {
        if self.input_type(handle)? != Some("number") || !self.is_changeable(handle)? {
            return Ok(None);
        }
        let Some(bounds) = self.bounds(handle)? else {
            return Ok(None);
        };
        let node = self.resolve(handle)?;
        let button = self
            .reveal_fragment(node)
            .and_then(|fragment| div_layout::spin_button::spin_button(&self.document, fragment));
        let Some((left, top, right, bottom)) = button else {
            return Ok(None);
        };
        let css = |value: f32| self.css_px(f64::from(value)) as f32;
        let (across, down) = (x - bounds.x, y - bounds.y);
        // A pixel that the box covers in part belongs to it
        // (native-popups-v1, `number_spin_shown`).
        let inside = (css(left)..css(right)).contains(&across)
            && down + 1.0 > css(top)
            && down < css(bottom);
        Ok(inside.then_some(down < css(top + bottom) / 2.0))
    }

    /// After an event of the mouse is routed to `target`: show the half of a
    /// number field's spin button that it is on, as Chromium does on macOS.
    pub(crate) fn hover_spin_button(
        &mut self,
        pointer_id: u64,
        target: Option<NodeHandle>,
        (x, y): (f32, f32),
    ) -> Result<(), EngineError> {
        if !cfg!(target_os = "macos") || self.pointers.touches.contains(&pointer_id) {
            return Ok(());
        }
        let half = match target {
            Some(target) => self.spin_button_at(target, x, y)?.map(|up| (target, up)),
            None => None,
        };
        if std::mem::replace(&mut self.spin_hovered, half) != half {
            self.mark_dirty(div_style::InvalidationClass::Paint);
        }
        Ok(())
    }

    /// Show a half of a number field's spin button pressed, or none.
    pub fn press_spin_button(
        &mut self,
        handle: NodeHandle,
        half: Option<bool>,
    ) -> Result<(), EngineError> {
        self.resolve(handle)?;
        if let Some(control) = self.controls.get_mut(&handle.index) {
            control.spinning = half;
            self.mark_dirty(div_style::InvalidationClass::Paint);
        }
        Ok(())
    }

    /// The right edge of an element's content box in the viewport.
    fn content_right(&mut self, handle: NodeHandle) -> Result<Option<f32>, EngineError> {
        let Some(bounds) = self.client_rects(handle)?.first().copied() else {
            return Ok(None);
        };
        let style = self.computed_style(handle)?;
        let padding = if style.padding_right.is_fixed() {
            style.padding_right.value()
        } else {
            0.0
        };
        Ok(Some(
            bounds.x + bounds.width - style.border_right_width as f32 - padding,
        ))
    }

    /// The value of a field with numbers, dates or times: a date in days
    /// since 1970, a month and a week in months and weeks since then, and
    /// times in seconds.
    pub fn field_number(&self, handle: NodeHandle) -> Result<Option<f64>, EngineError> {
        let Some(steps) = self.steps(handle)? else {
            return Ok(None);
        };
        let value = self.control_value(handle)?.unwrap_or_default();
        Ok(to_number(plain_kind(steps.kind), &value))
    }

    /// The smallest and the largest value a field takes.
    pub fn field_limits(
        &self,
        handle: NodeHandle,
    ) -> Result<(Option<f64>, Option<f64>), EngineError> {
        Ok(self
            .steps(handle)?
            .map_or((None, None), |steps| steps.ends()))
    }

    /// The allowed value nearest to `value` that isn't below it (`up`) or
    /// above it, within the field's limits.
    pub fn allowed_number(
        &self,
        handle: NodeHandle,
        value: f64,
        up: bool,
    ) -> Result<Option<f64>, EngineError> {
        let Some(steps) = self.steps(handle)? else {
            return Ok(None);
        };
        let value = if up {
            steps.at_or_above(value)
        } else {
            steps.at_or_below(value)
        };
        let (least, most) = steps.ends();
        Ok(Some(value).filter(|value| {
            least.is_none_or(|least| *value >= least) && most.is_none_or(|most| *value <= most)
        }))
    }

    /// Set a field from its number, or empty it. No event follows.
    pub fn set_field_number(
        &mut self,
        handle: NodeHandle,
        value: Option<f64>,
    ) -> Result<bool, EngineError> {
        let Some(steps) = self.steps(handle)? else {
            return Err(EngineError::InvalidInput("the control has no numbers"));
        };
        let text = match value {
            Some(value) => match number_text(steps.kind, value) {
                Some(text) => text,
                None => return Ok(false),
            },
            None => String::new(),
        };
        let before = self.control_value(handle)?.unwrap_or_default();
        self.set_control_value(handle, text)?;
        Ok(self.control_value(handle)?.unwrap_or_default() != before)
    }

    /// Go `count` steps up, or down where it is negative, from a field's
    /// value or from zero. Returns whether the value changed. A program can't
    /// step a field with `step="any"`; for the user it is a step of one.
    pub fn step_field(
        &mut self,
        handle: NodeHandle,
        count: i32,
        by_user: bool,
    ) -> Result<bool, EngineError> {
        let Some(steps) = self.steps(handle)? else {
            return Err(EngineError::InvalidInput("the control has no steps"));
        };
        if steps.step.is_none() && !by_user {
            return Err(EngineError::InvalidInput("the control has no steps"));
        }
        let from = self.field_number(handle)?.unwrap_or(0.0);
        match steps.stepped(from, f64::from(count)) {
            Some(value) if count != 0 => self.set_field_number(handle, Some(value)),
            _ => Ok(false),
        }
    }

    /// Move a range with the keyboard. Returns whether its value changed.
    pub fn move_range(&mut self, handle: NodeHandle, to: RangeMove) -> Result<bool, EngineError> {
        let Some(steps) = self.steps(handle)? else {
            return Ok(false);
        };
        let (Some(least), Some(most)) = steps.ends() else {
            return Ok(false);
        };
        let span = steps.max.unwrap_or(100.0) - steps.min.unwrap_or(0.0);
        let step = steps.step.unwrap_or(span / 100.0);
        let from = self.field_number(handle)?.unwrap_or(least);
        let value = match to {
            RangeMove::Step { up } => from + if up { step } else { -step },
            RangeMove::Page { up } => {
                let page = step.max(span / 10.0);
                from + if up { page } else { -page }
            }
            RangeMove::End { up: true } => most,
            RangeMove::End { up: false } => least,
        };
        let value = steps
            .aligned(value, f64::round)
            .clamp(least, most.max(least));
        self.set_field_number(handle, Some(value))
    }

    /// The value a range takes for `text`: a number within its limits and on
    /// one of its steps. `None` for other controls.
    pub(crate) fn range_value(&self, handle: NodeHandle, text: &str) -> Option<String> {
        if self.input_type(handle).ok()? != Some("range") {
            return None;
        }
        let steps = self.steps(handle).ok()??;
        let (min, max) = (steps.min?, steps.max?);
        let value = to_number("number", text).unwrap_or(min + (max - min) / 2.0);
        number_text("range", steps.nearest(value)?)
    }

    /// Give a range the value that its attributes leave after one of them
    /// changed: the authored one or the middle, on a step within the limits,
    /// in whatever order they came, as for an element in markup. A value that
    /// the user or the page set stays and is only brought within the limits.
    pub(crate) fn sanitize_range(&mut self, handle: NodeHandle) {
        let Some(control) = self
            .controls
            .get(&handle.index)
            .filter(|control| control.role == div_dom::FormControlRole::Range)
        else {
            return;
        };
        let authored = control.default_value.is_some() && !control.value_dirty;
        let text = if control.value_dirty {
            &control.value
        } else {
            control.default_value.as_deref().unwrap_or_default()
        };
        let (Some(value), Ok(node)) = (self.range_value(handle, text), self.resolve(handle)) else {
            return;
        };
        // What the painter shows for the attribute, which holds the live value
        // unless it is the authored one.
        let shown = self.steps(handle).ok().flatten().and_then(|steps| {
            let (min, max) = (steps.min?, steps.max?);
            let written = self.document.attribute(node, "value");
            let number = written.and_then(|text| to_number("number", text));
            let shown = number.unwrap_or(min + (max - min) / 2.0).clamp(min, max);
            number_text("range", shown)
        });
        if !authored && shown.as_deref() != Some(&value) {
            self.write_engine_attribute(node, "value", Some(&value));
        }
        if let Some(control) = self.controls.get_mut(&handle.index) {
            control.take_sanitized_value(value);
        }
    }

    /// The value of a range at `fraction` of its way from the lowest value to
    /// the highest. `None` for other controls.
    pub(crate) fn range_number_at(
        &self,
        handle: NodeHandle,
        fraction: f64,
    ) -> Result<Option<f64>, EngineError> {
        Ok(self.steps(handle)?.and_then(|steps| {
            let (min, max) = (steps.min?, steps.max?);
            steps.nearest(min + (max - min) * fraction)
        }))
    }

    /// How far a range's value is from its lowest value (0) to its highest
    /// (1), as the painter places the thumb.
    pub(crate) fn range_position(&self, handle: NodeHandle) -> Result<f64, EngineError> {
        let Some((min, max)) = self
            .steps(handle)?
            .and_then(|steps| Some((steps.min?, steps.max?)))
            .filter(|(min, max)| max > min)
        else {
            return Ok(0.0);
        };
        let value = self
            .field_number(handle)?
            .unwrap_or(min + (max - min) / 2.0);
        Ok(((value - min) / (max - min)).clamp(0.0, 1.0))
    }

    /// The colour an `<input type="color">` takes for `text`, as `#rrggbb`.
    /// `None` for other controls.
    pub(crate) fn color_value(&self, handle: NodeHandle, text: &str) -> Option<String> {
        if self.input_type(handle).ok()? != Some("color") {
            return None;
        }
        let color = div_style::parse_css_color(text.trim()).unwrap_or(Color::BLACK);
        let channel = |value: f32| (value * 255.0).round() as u8;
        Some(format!(
            "#{:02x}{:02x}{:02x}",
            channel(color.r),
            channel(color.g),
            channel(color.b)
        ))
    }
}

impl Engine {
    /// The files chosen in a file input.
    pub fn chosen_files(&self, handle: NodeHandle) -> Result<&[PathBuf], EngineError> {
        self.resolve(handle)?;
        Ok(self
            .controls
            .get(&handle.index)
            .map_or(&[], |control| &control.files))
    }

    /// Choose `files` in a file input: only the first without `multiple`.
    /// No event follows. Returns whether the choice changed.
    pub fn set_chosen_files(
        &mut self,
        handle: NodeHandle,
        mut files: Vec<PathBuf>,
    ) -> Result<bool, EngineError> {
        if self.input_type(handle)? != Some("file") {
            return Err(EngineError::InvalidInput("the control takes no files"));
        }
        if self.attribute(handle, "multiple")?.is_none() {
            files.truncate(1);
        }
        let control = self
            .controls
            .get_mut(&handle.index)
            .ok_or(EngineError::NotAControl)?;
        if control.files == files {
            return Ok(false);
        }
        // HTML section 4.10.5.4: a script reads the first name after a path
        // that never exists.
        control.value = files.first().map_or_else(String::new, |file| {
            format!("C:\\fakepath\\{}", file_name(file))
        });
        control.files = files;
        self.note_selector_state_change();
        self.mark_dirty(div_style::InvalidationClass::Intrinsic);
        Ok(true)
    }

    /// Setting a file input's `value` empties it, and does nothing else
    /// (HTML section 4.10.5.4). Returns whether `handle` is one.
    pub(crate) fn clear_file_input(
        &mut self,
        handle: NodeHandle,
        value: &str,
    ) -> Result<bool, EngineError> {
        if self.input_type(handle)? != Some("file") {
            return Ok(false);
        }
        if !value.is_empty() {
            return Err(EngineError::InvalidInput(
                "a file input's value can only be emptied",
            ));
        }
        self.set_chosen_files(handle, Vec::new())?;
        Ok(true)
    }

    /// The text beside a file input's button.
    pub(crate) fn file_label(&self, handle: NodeHandle) -> Result<String, EngineError> {
        Ok(match self.chosen_files(handle)? {
            [] => "No file chosen".to_owned(),
            [file] => file_name(file),
            files => format!("{} files", files.len()),
        })
    }
}

fn file_name(file: &std::path::Path) -> String {
    file.file_name()
        .unwrap_or_default()
        .to_string_lossy()
        .into_owned()
}

/// The type whose syntax a range's value has.
fn plain_kind(kind: &'static str) -> &'static str {
    match kind {
        "range" => "number",
        kind => kind,
    }
}

/// The days from 1970-01-01 to a date.
pub fn day_number(year: i64, month: i64, day: i64) -> i64 {
    days_since_1970(year, month, day)
}

/// The date that is `days` after 1970-01-01.
pub fn day_date(days: i64) -> (i64, i64, i64) {
    civil(days)
}

/// The ISO week number of the week `weeks` after the one of 1970-01-01.
pub fn week_of_year(weeks: i64) -> i64 {
    weeks - first_week(civil(weeks.saturating_mul(7)).0) + 1
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_and_texts_are_inverse() {
        for (kind, text) in [
            ("date", "2024-02-29"),
            ("month", "2026-12"),
            ("week", "2026-W53"),
            ("time", "23:59:07"),
            ("time", "09:30:00.5"),
            ("datetime-local", "2026-01-15T11:59"),
            ("number", "-2.5"),
        ] {
            let number = to_number(kind, text).unwrap();
            assert_eq!(number_text(kind, number).as_deref(), Some(text), "{kind}");
        }
    }

    #[test]
    fn a_number_outside_the_calendar_has_no_date() {
        let last = to_number("date", "275760-09-13").unwrap();
        assert_eq!(number_text("date", last).as_deref(), Some("275760-09-13"));
        assert_eq!(number_text("date", last + 1.0), None);
        let first = to_number("date", "0001-01-01").unwrap();
        assert_eq!(number_text("date", first).as_deref(), Some("0001-01-01"));
        assert_eq!(number_text("date", first - 1.0), None);
        for kind in ["date", "week", "datetime-local"] {
            for number in [f64::INFINITY, 1e300, 1e18, -1e18, -1e300, f64::NEG_INFINITY] {
                // A text that no field takes counts as none.
                let text = number_text(kind, number);
                assert!(
                    text.is_none_or(|text| to_number(kind, &text).is_none()),
                    "{kind} {number}"
                );
            }
        }
    }
}
