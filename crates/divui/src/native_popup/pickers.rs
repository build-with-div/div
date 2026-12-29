//! What opens a picker, and how the popups look.

use div_engine::NodeHandle;
use div_style::stylesheet::{CascadeOrigin, StyleSheet};

use crate::document::Document;
use crate::{Element, Error, Event, Modifiers};

/// The look of the popups, Div's own: flat, in the page's colour scheme, with
/// the blue of the other native controls. In a contrast theme the chosen part
/// is `Highlight`, and what only a shadow or a grey ground told has a line.
const LOOK: &str = "
.panel { position: absolute; left: 0; top: 0; box-sizing: border-box; width: max-content; overflow-x: hidden;
  overflow-y: auto; border: 1px solid #b4b4b4; background: #ffffff; color: #1a1a1a;
  font-family: system-ui, sans-serif; font-size: 13px; line-height: normal; cursor: default; }
.dark { border-color: #5c5c5c; background: #2b2b2b; color: #f0f0f0; }
.row { padding: 2px 12px 2px 4px; white-space: pre; }
.row[data-on] { background: #0075ff; color: #ffffff; }
.suggestion { display: flex; padding: 3px 12px 3px 8px; }
.hint { margin-left: 16px; color: #767676; }
.dark .hint { color: #a0a0a0; }
.row[data-on] .hint { color: #ffffff; }
.menu { padding: 4px 0; min-width: 160px; border-radius: 6px; }
.entry { display: flex; height: 24px; line-height: 24px; padding: 0 12px; white-space: pre; }
.entry[data-on] { background: #0075ff; color: #ffffff; }
.check { width: 18px; }
.label { flex-grow: 1; padding-right: 32px; }
.mnemonic { text-decoration: underline; }
.group { font-weight: bold; }
.off { color: #8c8c8c; }
.separator { height: 1px; margin: 4px 0; background: #c8c8c8; }
.dark .separator { background: #5c5c5c; }
.sides { display: flex; }
.month { padding: 8px; }
.head { display: flex; height: 28px; line-height: 28px; }
.title { flex-grow: 1; padding-left: 8px; font-weight: bold; }
.arrow { width: 28px; text-align: center; border-radius: 4px; }
.week { display: flex; }
.cell { width: 32px; height: 28px; line-height: 28px; text-align: center; border-radius: 4px; }
.wide { width: 56px; height: 36px; line-height: 36px; }
.name, .number, .other { color: #767676; }
.dark .name, .dark .number, .dark .other { color: #a0a0a0; }
.today { font-weight: bold; text-decoration: underline; }
.cell:hover, .arrow:hover, .command:hover, .item:hover { background: #e8e8e8; }
.dark .cell:hover, .dark .arrow:hover, .dark .command:hover, .dark .item:hover { background: #444444; }
.name:hover, .number:hover { background: transparent; }
.cell.gone, .command.gone { color: #b4b4b4; background: transparent; }
.dark .cell.gone, .dark .command.gone { color: #6e6e6e; }
.panel .on, .panel .on:hover { background: #0075ff; color: #ffffff; }
.foot { display: flex; justify-content: space-between; padding-top: 4px; }
.command { height: 26px; line-height: 26px; padding: 0 8px; border-radius: 4px; color: #0060d0; }
.dark .command { color: #6cb0ff; }
.focus { box-shadow: 0 0 0 2px #0075ff; }
.columns { display: flex; padding: 8px; }
.column { width: 44px; }
.item { height: 28px; line-height: 28px; text-align: center; border-radius: 4px; }
.colors { width: 216px; padding: 8px; }
.area { position: relative; width: 200px; height: 130px; }
.ring { position: absolute; box-sizing: border-box; width: 12px; height: 12px; border: 2px solid #ffffff;
  border-radius: 6px; box-shadow: 0 0 0 1px #000000; }
.hue { position: relative; width: 200px; height: 12px; margin-top: 12px;
  background: linear-gradient(to right, #ff0000, #ffff00, #00ff00, #00ffff, #0000ff, #ff00ff, #ff0000); }
.chosen { display: flex; margin-top: 12px; }
.sample { width: 28px; height: 28px; margin-right: 8px; }
.hex { flex-grow: 1; height: 26px; line-height: 26px; padding-left: 8px; border: 1px solid #b4b4b4; }
@media (forced-colors: active) {
  .row[data-on], .entry[data-on], .panel .on, .panel .on:hover {
    forced-color-adjust: none; background: Highlight; color: HighlightText; }
  .row[data-on] .hint { color: HighlightText; }
  .off, .panel .cell.gone, .panel .command.gone { color: GrayText; }
  .panel .separator { background: CanvasText; }
  .cell:hover, .arrow:hover, .command:hover, .item:hover { outline: 1px solid Highlight; outline-offset: -1px; }
  .panel .name:hover, .panel .number:hover, .panel .gone:hover { outline: none; }
  .panel .focus { outline: 2px solid Highlight; outline-offset: 0; }
  .area, .hue, .sample { forced-color-adjust: none; }
}
";

/// The popups' style sheet.
pub(super) fn sheet() -> StyleSheet {
    thread_local! {
        static SHEET: StyleSheet = StyleSheet::parse(LOOK)
            .unwrap_or_else(|_| StyleSheet::new(CascadeOrigin::Author));
    }
    SHEET.with(StyleSheet::clone)
}

impl Document {
    /// Open the picker of `control`, if it has one. Returns whether it has.
    pub(super) fn open_picker(&self, control: NodeHandle) -> Result<bool, Error> {
        if self.with_engine(|engine| engine.is_drop_down(control))? {
            self.open_select(control)?;
            return Ok(true);
        }
        match self.with_engine(|engine| engine.input_kind(control))?? {
            Some("date" | "month" | "week" | "datetime-local" | "time") => {
                self.open_date_picker(control)?;
            }
            Some("color") => self.open_color_picker(control)?,
            Some("file") => self.open_file_chooser(control)?,
            _ => return Ok(false),
        }
        Ok(true)
    }

    /// The default of a click: the button in a date or time field, a colour
    /// and a file field open their picker.
    pub(crate) fn open_clicked_picker(
        &self,
        target: NodeHandle,
        click: &Event,
    ) -> Result<(), Error> {
        let opens = match self.with_engine(|engine| engine.input_kind(target))?? {
            Some("color" | "file") => true,
            Some("date" | "month" | "week" | "datetime-local" | "time") => {
                click.mouse_info().is_some_and(|info| info.detail > 0)
                    && self.with_engine_mut(|engine| {
                        engine.is_on_picker_button(target, click.mouse_x)
                    })?
            }
            _ => false,
        };
        if opens && self.with_engine(|engine| engine.is_changeable(target))?? {
            self.open_picker(target)?;
        }
        Ok(())
    }
}

impl Element {
    /// Open this control's picker, as HTML's `showPicker()`: the list of a
    /// select, or the picker of a date, time, colour or file input. A control
    /// without a picker does nothing.
    ///
    /// Fails with [`Error::InvalidState`] when the control can't be changed,
    /// and with [`Error::NotAllowed`] when the user hasn't pressed a key or a
    /// button in the last five seconds.
    pub fn show_picker(&self) -> Result<(), Error> {
        let document = &self.document;
        let control = self.handle;
        if !document.with_engine(|engine| engine.is_changeable(control))?? {
            return Err(Error::InvalidState(
                "a disabled or read-only control has no picker",
            ));
        }
        if !document.inner.dialog_events.consume_transient_activation() {
            return Err(Error::NotAllowed(
                "a picker opens only after the user pressed something",
            ));
        }
        if !document.has_open_popup() {
            document.open_picker(control)?;
        }
        Ok(())
    }

    /// Whether this control's picker is open, as `:open` matches.
    pub fn is_picker_open(&self) -> Result<bool, Error> {
        let popup = self.document.top_popup();
        Ok(popup.is_some_and(|popup| popup.owner == Some(self.handle)))
    }

    /// Go `count` steps up from the value of a number, range, date or time
    /// input, or down where it is negative, as `stepUp()` and `stepDown()`
    /// do. No event follows. Fails for other controls and for `step="any"`.
    pub fn step_up(&self, count: i32) -> Result<(), Error> {
        let stepped = self
            .document
            .with_engine_mut(|engine| engine.step_field(self.handle, count, false));
        match stepped {
            Err(Error::Engine(div_engine::EngineError::InvalidInput(reason))) => {
                Err(Error::InvalidState(reason))
            }
            other => other.map(|_| ()),
        }
    }

    /// [`step_up`](Self::step_up) in the other direction.
    pub fn step_down(&self, count: i32) -> Result<(), Error> {
        self.step_up(count.saturating_neg())
    }

    /// The value of a number, range, date or time input as a number, as the
    /// DOM's `valueAsNumber`: a date or time in milliseconds since 1970, a
    /// month in months since then. `None` when the field has no value.
    pub fn value_as_number(&self) -> Result<Option<f64>, Error> {
        let (kind, number) = self.document.with_engine(|engine| {
            Ok::<_, div_engine::EngineError>((
                engine.input_kind(self.handle)?,
                engine.field_number(self.handle)?,
            ))
        })??;
        Ok(number.map(|number| (number - number_origin(kind)) * number_scale(kind)))
    }

    /// Set a number, range, date or time input from a number, as the DOM's
    /// `valueAsNumber` does: NaN empties it, and an infinite number is
    /// [`Error::InvalidArgument`]. No event follows.
    pub fn set_value_as_number(&self, value: f64) -> Result<(), Error> {
        if value.is_infinite() {
            return Err(Error::InvalidArgument("the number is infinite"));
        }
        let number = Some(value).filter(|value| !value.is_nan());
        let set = self.document.with_engine_mut(|engine| {
            let kind = engine.input_kind(self.handle)?;
            let number = number.map(|value| value / number_scale(kind) + number_origin(kind));
            engine.set_field_number(self.handle, number)
        });
        match set {
            Err(Error::Engine(div_engine::EngineError::InvalidInput(reason))) => {
                Err(Error::InvalidState(reason))
            }
            other => other.map(|_| ()),
        }
    }

    /// Where all chosen options are in a select's list of options.
    pub fn selected_indices(&self) -> Result<Vec<usize>, Error> {
        Ok(self
            .document
            .with_engine(|engine| engine.selected_indices(self.handle))??)
    }

    /// Choose exactly these options of a select. No event follows.
    pub fn set_selected_indices(&self, chosen: &[usize]) -> Result<(), Error> {
        self.document
            .with_engine_mut(|engine| engine.choose_options(self.handle, chosen))
            .map(|_| ())
    }
}

/// How many of the DOM's units one of the engine's is.
fn number_scale(kind: Option<&str>) -> f64 {
    match kind {
        Some("date") => 86_400_000.0,
        Some("week") => 7.0 * 86_400_000.0,
        Some("time" | "datetime-local") => 1000.0,
        _ => 1.0,
    }
}

/// The engine's number at the DOM's zero: a week counts from its Monday, and
/// the week of 1970-01-01 starts three days before it.
fn number_origin(kind: Option<&str>) -> f64 {
    match kind {
        Some("week") => 3.0 / 7.0,
        _ => 0.0,
    }
}

impl Document {
    /// Click a control with the keyboard, which opens its picker.
    pub(super) fn click_with_key(&self, control: NodeHandle) -> Result<(), Error> {
        self.dispatch_keyboard_click(control, Modifiers::NONE)
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn the_popups_style_sheet_parses() {
        assert!(super::StyleSheet::parse(super::LOOK).is_ok());
    }
}
