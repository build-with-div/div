//! The caret of a text control in its laid-out lines: moves by line and page,
//! the mouse, and scrolling that keeps the caret in view.
//!
//! The expected moves, selections and scroll offsets are recorded from
//! Chromium 147 in `tests/fidelity/fixtures/text-control-v1`.

mod field_menu;

use div_compositor::SceneRect;
use div_dom::{ElementTag, FormControlRole, TextCaret};
use div_layout::text_control::{line_scroll_range, value_editor, TextControlEditor};
use div_style::InvalidationClass;

use crate::interaction::SelectionDirection;
use crate::mac_editing::{extended, moved_end, Reach};
use crate::paragraph_moves::edge_line;
use crate::text_entry::{self, EditKind, Replacement, TextKind};
use crate::{Engine, EngineError, NodeHandle};

/// A caret move that depends on how the text is laid out.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CaretMove {
    LineUp,
    LineDown,
    LineStart,
    LineEnd,
    ParagraphUp,
    ParagraphDown,
    /// The start of the caret's paragraph.
    ParagraphStart,
    /// The end of the caret's paragraph.
    ParagraphEnd,
    PageUp,
    PageDown,
}

/// What repeated clicks select, and dragging extends by.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum PressUnit {
    Caret,
    Word,
    Paragraph,
}

/// The press that made a control's selection.
#[derive(Debug, Clone, Copy)]
struct Press {
    control: NodeHandle,
    unit: PressUnit,
    /// The selection the press itself made.
    origin: (usize, usize),
    /// The button is down.
    held: bool,
    /// The press was on the selection: a release puts the caret there, and a
    /// drag moves the selected text.
    on_selection: Option<TextDrag>,
}

/// A drag of selected text.
#[derive(Debug, Clone, Copy)]
struct TextDrag {
    /// Where the text would go, once the pointer has moved.
    to: Option<usize>,
}

#[derive(Debug, Default)]
pub(crate) struct TextPress {
    press: Option<Press>,
    /// Counts what shows the caret anew: moves, edits and focus.
    caret_generation: u64,
}

impl TextPress {
    /// The selection now comes from something else, so a later shift-click
    /// extends it by characters.
    pub(crate) fn forget_press(&mut self) {
        self.press = None;
    }
}

/// The caret's width, one CSS pixel, on whole device pixels.
fn caret_width(zoom: f64) -> f32 {
    zoom.floor().max(1.0) as f32
}

impl Engine {
    pub(crate) fn text_kind(&self, handle: NodeHandle) -> Result<TextKind, EngineError> {
        Ok(match self.element_tag(handle)? {
            ElementTag::TextArea => TextKind::MultiLine,
            _ => TextKind::of_input(self.attribute(handle, "type")?),
        })
    }

    /// `maxlength`, which a number field doesn't have.
    pub(crate) fn text_limit(&self, handle: NodeHandle) -> Result<Option<usize>, EngineError> {
        if self.text_kind(handle)? == TextKind::Number {
            return Ok(None);
        }
        Ok(text_entry::max_length(self.attribute(handle, "maxlength")?))
    }

    /// HTML's value sanitization for the text controls; other values stay.
    pub(crate) fn sanitized_value(
        &self,
        handle: NodeHandle,
        value: String,
    ) -> Result<String, EngineError> {
        let hidden = self
            .attribute(handle, "type")?
            .is_some_and(|kind| kind.eq_ignore_ascii_case("hidden"));
        if hidden || !self.is_text_control(handle) {
            // The date and time types take only a valid value of their own.
            let dated = match self.input_type(handle)? {
                Some(kind @ ("date" | "month" | "week" | "time" | "datetime-local")) => Some(kind),
                _ => None,
            };
            let invalid =
                dated.is_some_and(|kind| crate::form_validation::to_number(kind, &value).is_none());
            return Ok(match dated {
                _ if invalid => String::new(),
                Some("datetime-local") => crate::form_validation::normalized_local_time(&value),
                _ => value,
            });
        }
        Ok(self.text_kind(handle)?.sanitize(&value))
    }

    fn is_text_control(&self, handle: NodeHandle) -> bool {
        self.controls.get(&handle.index).is_some_and(|control| {
            matches!(
                control.role,
                FormControlRole::TextInput | FormControlRole::TextArea
            )
        })
    }

    /// A control's value as a program reads it. The text an email or number
    /// field shows can differ from it: spaces around an address, or a text
    /// that is not a number yet, whose value is empty.
    pub fn control_value(&self, handle: NodeHandle) -> Result<Option<String>, EngineError> {
        let Some(control) = self.control_state(handle)? else {
            return Ok(None);
        };
        if control.role == FormControlRole::Select {
            // The value of the first option that is chosen, by the user, a
            // program, or because one always is.
            return match self.chosen_options(handle)?.first() {
                Some(&option) => self.option_value(option).map(Some),
                None => Ok(Some(String::new())),
            };
        }
        if !self.is_text_control(handle) {
            return Ok(Some(control.value.clone()));
        }
        Ok(Some(self.text_kind(handle)?.value_of(&control.value)))
    }

    /// Give a control the value of a state that its own events write, as a
    /// view's binding does after each of them.
    ///
    /// A text, date or time field that already has the value keeps the text it
    /// shows ("1." for 1, a date without its month for no value), its caret
    /// and what it knows of the user's edit. Any other value is set as
    /// [`Self::set_control_value`] sets it.
    pub fn follow_control_value(
        &mut self,
        handle: NodeHandle,
        value: &str,
    ) -> Result<(), EngineError> {
        if !self.has_control_value(handle, value)? {
            return self.set_control_value(handle, value);
        }
        if let Some(control) = self.controls.get_mut(&handle.index) {
            control.value_dirty = true;
        }
        Ok(())
    }

    /// Whether setting `value` would tell a text, date or time field nothing
    /// new.
    fn has_control_value(&self, handle: NodeHandle, value: &str) -> Result<bool, EngineError> {
        let is_date = self.date_kind(handle).is_some();
        if !is_date && !self.is_text_control(handle) {
            return Ok(false);
        }
        let held = self.control_value(handle)?.unwrap_or_default();
        // A number field has the value "1.e5" for a user who typed it, but
        // takes it from no program.
        if !is_date && held == value {
            return Ok(true);
        }
        let value = self.sanitized_value(handle, value.to_owned())?;
        if held == value {
            return Ok(true);
        }
        // While the user edits, the state may spell the same number or time
        // another way: a number type prints 1 for "1.0", on the way to
        // "1.05", and a time type prints the seconds the field leaves out.
        let kind = self.input_type(handle)?.unwrap_or_default();
        let number = |text: &str| crate::form_validation::to_number(kind, text);
        let (Some(new), Some(old)) = (number(&value), number(&held)) else {
            return Ok(false);
        };
        let control = &self.controls[&handle.index];
        Ok(new == old
            && if is_date {
                self.focused == Some(handle)
                    && control.date_edit.is_some()
                    && !control.date_outdated
            } else {
                // Any other spelling, such as "1.00", is a text of its own.
                control.pending_user_edit && new.to_string() == value
            })
    }

    /// Tell painting where the caret is, and show it: a caret that moves is in
    /// the visible phase of its blink.
    pub(crate) fn show_caret(&mut self, handle: NodeHandle) {
        let Some(control) = self.controls.get(&handle.index) else {
            return;
        };
        let upstream = control.caret_upstream;
        self.text_entry.caret_generation = self.text_entry.caret_generation.wrapping_add(1);
        if let Ok(node) = self.resolve(handle) {
            self.document.node_mut(node).text_caret = TextCaret {
                hidden: false,
                upstream,
            };
        }
    }

    /// The focused control that shows a caret: one the user may edit, without
    /// a selection, in the window that has the focus.
    fn caret_control(&self) -> Option<NodeHandle> {
        self.focused_in_window().filter(|&control| {
            self.controls
                .get(&control.index)
                .is_some_and(|state| state.selection_anchor == state.selection_focus)
                && self.can_edit_text(control).unwrap_or(false)
        })
    }

    pub(crate) fn restart_editing_caret_blink(&mut self) {
        self.text_entry.caret_generation = self.text_entry.caret_generation.wrapping_add(1);
        self.page_selection.caret_hidden = false;
    }

    /// A number that changes whenever the caret is shown anew, so that its
    /// blinking starts over. `None` while there is no caret.
    pub fn caret_generation(&self) -> Option<u64> {
        (self.caret_control().is_some() || self.editing_caret_point().is_some())
            .then_some(self.text_entry.caret_generation)
    }

    /// Show or hide the focused control's caret, as it blinks. Returns whether
    /// there is a caret that changed.
    pub fn set_caret_visible(&mut self, visible: bool) -> bool {
        let Some(control) = self.caret_control() else {
            let Some((host, _)) = self.editing_caret_point() else {
                return false;
            };
            if self.page_selection.caret_hidden != visible {
                return false;
            }
            self.page_selection.caret_hidden = !visible;
            if let Ok(node) = self.resolve(host) {
                self.mark_dirty_node(InvalidationClass::Paint, node);
            }
            return true;
        };
        let Ok(node) = self.resolve(control) else {
            return false;
        };
        let caret = &mut self.document.node_mut(node).text_caret;
        if caret.hidden != visible {
            return false;
        }
        caret.hidden = !visible;
        self.mark_dirty_node(InvalidationClass::Paint, node);
        true
    }

    /// The control's laid-out value. `None` without a box.
    fn text_editor(
        &mut self,
        handle: NodeHandle,
    ) -> Result<Option<TextControlEditor>, EngineError> {
        let node = self.resolve(handle)?;
        if !self.is_text_control(handle) || !self.node_is_connected(node) {
            return Ok(None);
        }
        self.update()?;
        Ok(self
            .reveal_fragment(node)
            .and_then(|fragment| value_editor(&self.document, fragment)))
    }

    /// The text offset under a viewport point in CSS pixels, whether it is at
    /// the end of a wrapped line, and whether the point is on selected text.
    fn text_offset_at(
        &mut self,
        handle: NodeHandle,
        x: f32,
        y: f32,
    ) -> Result<Option<(usize, bool, bool)>, EngineError> {
        let Some(editor) = self.text_editor(handle)? else {
            return Ok(None);
        };
        let node = self.resolve(handle)?;
        let Some(inverse) = self
            .hit_map()
            .worlds
            .get(&node)
            .and_then(|world| world.inverse())
        else {
            return Ok(None);
        };
        let (x, y) = self.device_point(x, y);
        let (x, y) = inverse.project_point(x, y);
        let data = self.document.node(node);
        let x = x - editor.origin.0 + data.scroll_left;
        let y = y - editor.origin.1 + data.scroll_top;
        let layout = &editor.layout;
        let (start, end) = self.controls[&handle.index].selection();
        let on_selection = layout.selection_rects(start, end).iter().any(|rect| {
            (rect.x..rect.x + rect.width).contains(&x)
                && (rect.y..rect.y + rect.height).contains(&y)
        });
        let (offset, upstream) = if y < 0.0 {
            // Above the first line is before the text, and below the last one
            // is after it.
            (0, false)
        } else if y >= layout.height() {
            (layout.len(), false)
        } else {
            layout.offset_at(x, y)
        };
        Ok(Some((offset, upstream, on_selection)))
    }

    /// Select for the user and put the caret on the right line.
    fn select_text(
        &mut self,
        handle: NodeHandle,
        anchor: usize,
        focus: usize,
        upstream: bool,
        column: Option<f32>,
    ) -> Result<bool, EngineError> {
        let control = self
            .controls
            .get_mut(&handle.index)
            .ok_or(EngineError::NotEditable)?;
        control.finish_composition();
        let before = (
            control.selection_anchor,
            control.selection_focus,
            control.caret_upstream,
        );
        control.user_select(anchor, focus);
        control.caret_upstream = upstream;
        control.caret_column = column;
        self.sync_selection_attributes(handle);
        self.mark_dirty(InvalidationClass::Paint);
        Ok(before != (anchor, focus, upstream))
    }

    /// Move the caret, or the end of the selection, through the control's
    /// lines. Returns whether it moved, or `None` if the control has no box.
    pub fn move_caret(
        &mut self,
        handle: NodeHandle,
        step: CaretMove,
        extend: bool,
    ) -> Result<Option<bool>, EngineError> {
        if self.is_effectively_disabled(handle)? {
            return Err(EngineError::NotEditable);
        }
        let Some(editor) = self.text_editor(handle)? else {
            return Ok(None);
        };
        let page = matches!(step, CaretMove::PageUp | CaretMove::PageDown);
        if page && !editor.multiline {
            return Ok(Some(false));
        }
        self.text_entry.forget_press();
        let layout = &editor.layout;
        let control = &self.controls[&handle.index];
        let (anchor, focus) = (control.selection_anchor, control.selection_focus);
        let reach = match step {
            CaretMove::LineStart | CaretMove::LineEnd => Reach::LineEdge,
            CaretMove::ParagraphStart | CaretMove::ParagraphEnd => Reach::Edge,
            CaretMove::PageUp | CaretMove::PageDown => Reach::Page,
            _ => Reach::Line,
        };
        let down = matches!(
            step,
            CaretMove::LineDown | CaretMove::PageDown | CaretMove::ParagraphDown
        );
        let forward = down || matches!(step, CaretMove::LineEnd | CaretMove::ParagraphEnd);
        let (from, from_anchor) =
            moved_end(self.mac_editing, (anchor, focus), forward, (reach, extend));
        let upstream = control.caret_upstream && !from_anchor;
        let line = layout.line_at(from, upstream);
        let last = layout.lines.len() - 1;
        // A move by lines stays in the column of the focus, wherever it starts.
        let own_column = !from_anchor || reach == Reach::Line;
        let column = control
            .caret_column
            .filter(|_| own_column)
            .unwrap_or_else(|| {
                let at = if own_column {
                    (focus, control.caret_upstream)
                } else {
                    (from, upstream)
                };
                layout.caret_rect(at.0, at.1, 0.0).x
            });
        // Seven eighths of the visible height, in whole lines.
        let visible = editor.viewport.3 - editor.viewport.1;
        let page_lines = ((visible * 0.875 / layout.line_height).floor() as usize).max(1);
        let target = match step {
            CaretMove::LineStart
            | CaretMove::LineEnd
            | CaretMove::ParagraphStart
            | CaretMove::ParagraphEnd => None,
            CaretMove::LineUp => Some(line.checked_sub(1)),
            CaretMove::LineDown => Some(Some(line + 1).filter(|line| *line <= last)),
            // A page that reaches the first or the last line goes to the edge
            // of the text.
            CaretMove::PageUp => Some(line.checked_sub(page_lines).filter(|line| *line > 0)),
            CaretMove::PageDown => Some(Some(line + page_lines).filter(|line| *line < last)),
            CaretMove::ParagraphUp => {
                Some((0..line).rev().find(|line| layout.lines[*line].hard_break))
            }
            CaretMove::ParagraphDown => Some(
                (line..last)
                    .find(|line| layout.lines[*line].hard_break)
                    .map(|line| line + 1),
            ),
        };
        let ((offset, upstream), column) = match target {
            None => (
                match step {
                    CaretMove::ParagraphStart | CaretMove::ParagraphEnd => {
                        let ends = |line: usize| layout.lines[line].hard_break;
                        let line = edge_line(ends, last, line, forward);
                        (layout.line_edge(line, forward).0, false)
                    }
                    _ => layout.line_edge(line, forward),
                },
                None,
            ),
            Some(Some(line)) => (layout.offset_on_line(line, column), Some(column)),
            // Past the first or last line, the text's start or end.
            Some(None) if down => ((layout.len(), false), Some(column)),
            Some(None) => ((0, false), Some(column)),
        };
        let moved = if extend && from_anchor {
            self.select_text(handle, offset, focus, control.caret_upstream, None)?
        } else {
            let to = match extend {
                true => extended(self.mac_editing, (anchor, focus), offset, reach),
                false => offset,
            };
            let anchor = if extend { anchor } else { to };
            self.select_text(handle, anchor, to, upstream && to == offset, column)?
        };
        if page && !extend && moved {
            // The caret's new line goes to the top of the control.
            let top = editor.layout.lines[editor.layout.line_at(offset, upstream)].top;
            let left = self.document.node(self.resolve(handle)?).scroll_left;
            self.scroll_text(handle, left, editor.origin.1 - editor.viewport.1 + top)?;
        }
        self.reveal_caret(handle)?;
        Ok(Some(moved))
    }

    /// The primary button went down in a control. `clicks` is the press's
    /// click count; `extend` keeps the selection's anchor, as Shift does.
    /// Returns whether the control handles the press.
    pub fn press_text(
        &mut self,
        handle: NodeHandle,
        x: f32,
        y: f32,
        clicks: u32,
        extend: bool,
    ) -> Result<bool, EngineError> {
        if self.press_date_field(handle, x)? {
            return Ok(true);
        }
        if !self.is_text_control(handle) || self.is_effectively_disabled(handle)? {
            return Ok(false);
        }
        let Some((offset, upstream, selected)) = self.text_offset_at(handle, x, y)? else {
            return Ok(false);
        };
        let previous = self
            .text_entry
            .press
            .filter(|press| press.control == handle);
        if extend {
            let anchor = self.controls[&handle.index].selection_anchor;
            self.text_entry.press = Some(Press {
                held: true,
                on_selection: None,
                ..previous.unwrap_or(Press {
                    control: handle,
                    unit: PressUnit::Caret,
                    origin: (anchor, anchor),
                    held: true,
                    on_selection: None,
                })
            });
            return self.extend_press(handle, offset, upstream).map(|()| true);
        }
        let control = &self.controls[&handle.index];
        let unit = match clicks {
            0 | 1 => PressUnit::Caret,
            2 => PressUnit::Word,
            _ => PressUnit::Paragraph,
        };
        let origin = match unit {
            PressUnit::Caret => (offset, offset),
            PressUnit::Word => text_entry::word_at(&control.value, offset, control.password),
            PressUnit::Paragraph => text_entry::paragraph_at(&control.value, offset),
        };
        let on_selection = unit == PressUnit::Caret && selected;
        if !on_selection {
            let upstream = upstream && unit == PressUnit::Caret;
            self.select_text(handle, origin.0, origin.1, upstream, None)?;
        }
        self.text_entry.press = Some(Press {
            control: handle,
            unit,
            origin,
            held: true,
            on_selection: on_selection.then_some(TextDrag { to: None }),
        });
        // The text stays where it is, also under a selection that ends out of
        // view (`text-control-v1`, `area_press_at_edge`).
        Ok(true)
    }

    fn extend_press(
        &mut self,
        handle: NodeHandle,
        offset: usize,
        upstream: bool,
    ) -> Result<(), EngineError> {
        let Some(press) = self.text_entry.press else {
            return Ok(());
        };
        let control = &self.controls[&handle.index];
        let (start, end) = match press.unit {
            PressUnit::Caret => (offset, offset),
            PressUnit::Word => text_entry::word_at(&control.value, offset, control.password),
            PressUnit::Paragraph => text_entry::paragraph_at(&control.value, offset),
        };
        let (anchor, focus) = if offset < press.origin.0 {
            (press.origin.1, start)
        } else {
            (press.origin.0, end.max(press.origin.1))
        };
        self.select_text(handle, anchor, focus, upstream && focus == offset, None)?;
        self.reveal_caret(handle)
    }

    /// The control whose text the held button selects.
    pub fn pressed_text(&self) -> Option<NodeHandle> {
        self.text_entry
            .press
            .filter(|press| press.held)
            .map(|press| press.control)
            .filter(|control| self.resolve(*control).is_ok())
    }

    /// The pointer moved with the button down: extend the selection that
    /// [`Self::press_text`] began to the nearest text, wherever the point is.
    pub fn drag_text(&mut self, x: f32, y: f32) -> Result<(), EngineError> {
        let Some(control) = self.pressed_text() else {
            return Ok(());
        };
        let Some((offset, upstream, _)) = self.text_offset_at(control, x, y)? else {
            return Ok(());
        };
        if let Some(drag) = self
            .text_entry
            .press
            .as_mut()
            .and_then(|press| press.on_selection.as_mut())
        {
            drag.to = Some(offset);
            return Ok(());
        }
        self.extend_press(control, offset, upstream)
    }

    /// The button is up again. A press on the selection that did not move
    /// puts the caret there now. Returns the offset that a drag of the
    /// selection dropped its text at, for [`Self::move_selected_text`].
    pub fn release_text(&mut self) -> Result<Option<usize>, EngineError> {
        let Some(control) = self.pressed_text() else {
            self.text_entry.forget_press();
            return Ok(None);
        };
        let Some(press) = &mut self.text_entry.press else {
            return Ok(None);
        };
        press.held = false;
        let offset = press.origin.0;
        match press.on_selection.take() {
            Some(TextDrag { to: None }) => {
                self.select_text(control, offset, offset, false, None)?;
                Ok(None)
            }
            Some(TextDrag { to }) => {
                let (start, end) = self.controls[&control.index].selection();
                Ok(to.filter(|to| *to < start || end < *to))
            }
            None => Ok(None),
        }
    }

    /// The press ended without a release: its selection stays as it is, and
    /// text that was dragged is dropped nowhere.
    pub fn cancel_text_press(&mut self) {
        if let Some(press) = &mut self.text_entry.press {
            press.held = false;
            press.on_selection = None;
        }
    }

    /// Put the caret at `offset`, or at the end of a shorter value.
    pub fn place_caret_within(
        &mut self,
        handle: NodeHandle,
        offset: usize,
    ) -> Result<(), EngineError> {
        self.resolve(handle)?;
        let control = self
            .controls
            .get_mut(&handle.index)
            .ok_or(EngineError::NotEditable)?;
        let offset = crate::interaction::scalar_boundary(&control.value, offset);
        control.select((offset, offset, SelectionDirection::Forward));
        self.sync_selection_attributes(handle);
        Ok(())
    }

    /// Move the selected text to `offset`, outside the selection, and select
    /// it there, as one undo step.
    pub fn move_selected_text(
        &mut self,
        handle: NodeHandle,
        offset: usize,
    ) -> Result<(), EngineError> {
        if !self.can_edit_text(handle)? {
            return Err(EngineError::NotEditable);
        }
        let control = self
            .controls
            .get_mut(&handle.index)
            .ok_or(EngineError::NotEditable)?;
        let (start, end) = control.selection();
        if !control.value.is_char_boundary(offset) || (start..=end).contains(&offset) {
            return Err(EngineError::InvalidSelection);
        }
        let moved = &control.value[start..end];
        let (at, until, text) = if offset < start {
            let text = [moved, &control.value[offset..start]].concat();
            (offset, end, text)
        } else {
            let text = [&control.value[end..offset], moved].concat();
            (start, offset, text)
        };
        let before = control.value.clone();
        control.edit(&Replacement {
            at,
            removed: until - at,
            inserted: &text,
            kind: EditKind::Single,
            closes: true,
        });
        let from = if offset < start {
            offset
        } else {
            offset - (end - start)
        };
        control.select((from, from + end - start, SelectionDirection::Forward));
        control.note_user_edit(&before);
        self.publish_text_edit(handle)
    }

    /// The caret's box in the viewport, in CSS pixels: left, top, width and
    /// height. An input method puts its window there.
    pub fn caret_client_rect(
        &mut self,
        handle: NodeHandle,
    ) -> Result<Option<(f32, f32, f32, f32)>, EngineError> {
        self.text_offset_client_rect(handle, false)
    }

    /// The caret's box at the start of the selection, as
    /// [`Self::caret_client_rect`] gives it at the selection's focus. A
    /// keyboard context menu opens there.
    pub fn selection_start_client_rect(
        &mut self,
        handle: NodeHandle,
    ) -> Result<Option<(f32, f32, f32, f32)>, EngineError> {
        self.text_offset_client_rect(handle, true)
    }

    fn text_offset_client_rect(
        &mut self,
        handle: NodeHandle,
        start: bool,
    ) -> Result<Option<(f32, f32, f32, f32)>, EngineError> {
        let Some(editor) = self.text_editor(handle)? else {
            return Ok(None);
        };
        let node = self.resolve(handle)?;
        let Some(world) = self.hit_map().worlds.get(&node) else {
            return Ok(None);
        };
        let control = &self.controls[&handle.index];
        let data = self.document.node(node);
        let first = control.selection_anchor.min(control.selection_focus);
        let (offset, upstream) = if !start || first == control.selection_focus {
            (control.selection_focus, control.caret_upstream)
        } else {
            (first, false)
        };
        let rect = editor
            .layout
            .caret_rect(offset, upstream, caret_width(self.document.zoom()));
        let left = editor.origin.0 + rect.x - data.scroll_left;
        let top = editor.origin.1 + rect.y - data.scroll_top;
        let (x, y) = world.project_point(left, top);
        let (right, bottom) = world.project_point(left + rect.width, top + rect.height);
        let css = |value: f32| self.css_px(f64::from(value)) as f32;
        Ok(Some((
            css(x.min(right)),
            css(y.min(bottom)),
            css((right - x).abs()),
            css((bottom - y).abs()),
        )))
    }

    /// Scroll the control to show the caret as after typing, and return the
    /// box, in device pixels of the viewport, that the scrollers around it
    /// have to show.
    ///
    /// Measured in pinned Chromium 147 (`caret.json`, at 1 and 1.25): the
    /// caret is one CSS pixel wide with its middle at the text's edge, starts
    /// on a whole pixel of the control, and covers all the device pixels it
    /// touches where the control is. Also returns how much lower than its
    /// exact place the caret is then: one that goes to the middle of a scroller
    /// is measured there (`tab-reveal-v1`, `script/field`).
    pub(crate) fn expose_caret(
        &mut self,
        handle: NodeHandle,
    ) -> Result<Option<(SceneRect, f32)>, EngineError> {
        self.reveal_caret(handle)?;
        self.update()?;
        let Some(editor) = self.text_editor(handle)? else {
            return Ok(None);
        };
        let node = self.resolve(handle)?;
        let Some(world) = self.hit_map().worlds.get(&node) else {
            return Ok(None);
        };
        let zoom = self.document.zoom();
        let control = &self.controls[&handle.index];
        let rect = editor.layout.caret_rect(
            control.selection_focus,
            control.caret_upstream,
            caret_width(zoom),
        );
        let width = zoom.max(1.0) as f32;
        let start = editor.layout.overflow.0.min(rect.x);
        let caret = SceneRect {
            x: (editor.origin.0 + (rect.x - width / 2.0).max(start)).round(),
            y: (editor.origin.1 + rect.y).round(),
            width,
            height: rect.height.round(),
        };
        let lowered = caret.y - (editor.origin.1 + rect.y);
        let data = self.document.node(node);
        let (scroll_x, scroll_y) = (data.scroll_left, data.scroll_top);
        let exposed = |x: f32, y: f32| {
            let shown = world.project_rect(SceneRect {
                x: caret.x - x,
                y: caret.y - y,
                ..caret
            });
            // Positions are multiples of 1/64; leave out the error of a float.
            let (left, top) = ((shown.x + 0.005).floor(), (shown.y + 0.005).floor());
            SceneRect {
                x: left,
                y: top,
                width: (shown.x + shown.width - 0.005).ceil() - left,
                height: (shown.y + shown.height - 0.005).ceil() - top,
            }
        };
        let shown = exposed(scroll_x, scroll_y);
        let local = world
            .inverse()
            .map_or(shown, |inverse| inverse.project_rect(shown));
        let short = |start: f32, end: f32, from: f32, to: f32| {
            if start < from {
                (start - from).round()
            } else {
                (end - to).max(0.0).round()
            }
        };
        let (left, top, right, bottom) = editor.viewport;
        let (x, y) = (
            short(local.x, local.x + local.width, left, right),
            short(local.y, local.y + local.height, top, bottom),
        );
        if (x, y) == (0.0, 0.0) {
            return Ok(Some((shown, lowered)));
        }
        self.scroll_text(handle, scroll_x + x, scroll_y + y)?;
        let data = self.document.node(node);
        Ok(Some((exposed(data.scroll_left, data.scroll_top), lowered)))
    }

    /// Scroll the control as little as it takes to show the caret.
    pub fn reveal_caret(&mut self, handle: NodeHandle) -> Result<(), EngineError> {
        self.reveal_caret_at(handle, false)
    }

    /// With `focusing`, a caret that is out of view goes to the middle, and a
    /// selection that is partly in view leaves the control as it is.
    fn reveal_caret_at(&mut self, handle: NodeHandle, focusing: bool) -> Result<(), EngineError> {
        let Some(editor) = self.text_editor(handle)? else {
            return Ok(());
        };
        let width = caret_width(self.document.zoom());
        let control = &self.controls[&handle.index];
        let mut rect =
            editor
                .layout
                .caret_rect(control.selection_focus, control.caret_upstream, width);
        let selects = control.selection_anchor != control.selection_focus;
        if focusing && selects {
            let anchor = editor
                .layout
                .caret_rect(control.selection_anchor, false, width);
            let right = (rect.x + rect.width).max(anchor.x + anchor.width);
            let bottom = (rect.y + rect.height).max(anchor.y + anchor.height);
            rect.x = rect.x.min(anchor.x);
            rect.y = rect.y.min(anchor.y);
            rect.width = right - rect.x;
            rect.height = bottom - rect.y;
        }
        let data = self.document.node(self.resolve(handle)?);
        let shown = |offset: f32, start: f32, end: f32, size: f32| {
            let hidden = end <= offset || start >= offset + size;
            if focusing && hidden {
                ((start + end - size) / 2.0).round()
            } else if focusing && selects {
                offset
            } else if start < offset {
                start
            } else if end > offset + size {
                end - size
            } else {
                offset
            }
        };
        let (view_left, view_top, view_right, view_bottom) = editor.viewport;
        let left = editor.origin.0 - view_left + rect.x;
        let top = editor.origin.1 - view_top + rect.y;
        let x = shown(
            data.scroll_left,
            left,
            left + rect.width,
            view_right - view_left,
        );
        let y = shown(
            data.scroll_top,
            top,
            top + rect.height,
            view_bottom - view_top,
        );
        self.scroll_text(handle, x, y)
    }

    /// Scroll a text control to an offset in device pixels, as far as its
    /// text goes.
    fn scroll_text(&mut self, handle: NodeHandle, x: f32, y: f32) -> Result<(), EngineError> {
        let (x, y) = self.clamp_scroll_offset(handle, f64::from(x), f64::from(y))?;
        self.scroll_to_resolved(handle, x, y)
    }

    /// How far a single line can scroll, in device pixels: its text beyond the
    /// left and the right edge of the control. `None` for any other node.
    pub(crate) fn text_line_scroll_range(&self, node: div_dom::NodeId) -> Option<(f32, f32)> {
        if self.document.node(node).form_control != Some(FormControlRole::TextInput) {
            return None;
        }
        line_scroll_range(&self.document, self.reveal_fragment(node)?)
    }

    /// The value changed under a scrolled control.
    pub(crate) fn keep_text_scroll_in_range(
        &mut self,
        handle: NodeHandle,
    ) -> Result<(), EngineError> {
        let data = self.document.node(self.resolve(handle)?);
        let (x, y) = (data.scroll_left, data.scroll_top);
        if (x, y) == (0.0, 0.0) || !self.is_text_control(handle) {
            return Ok(());
        }
        self.scroll_text(handle, x, y)
    }

    /// The control took the focus: show its caret, or first select everything,
    /// as the Tab key does in a single-line field.
    pub fn focus_text(&mut self, handle: NodeHandle, select_all: bool) -> Result<(), EngineError> {
        if !self.is_text_control(handle) {
            return Ok(());
        }
        let control = &self.controls[&handle.index];
        if select_all && control.role == FormControlRole::TextInput {
            let end = control.value.len();
            self.text_entry.forget_press();
            self.select_text(handle, 0, end, false, None)?;
        }
        self.clear_page_selection();
        self.show_caret(handle);
        self.reveal_caret_at(handle, true)
    }

    /// A press gave the control the focus. The text stays where it is, also
    /// when its old caret is out of view: the press puts the caret under the
    /// pointer (`text-control-v1`, `area_press_far_from_caret`).
    pub fn focus_text_by_press(&mut self, handle: NodeHandle) {
        if self.is_text_control(handle) {
            self.clear_page_selection();
            self.show_caret(handle);
        }
    }

    /// The control lost the focus: a single line shows its start again, and
    /// typing after this is another undo step.
    pub fn blur_text(&mut self, handle: NodeHandle) -> Result<(), EngineError> {
        if self.resolve(handle).is_err() || !self.is_text_control(handle) {
            return Ok(());
        }
        self.text_entry.forget_press();
        if let Some(control) = self.controls.get_mut(&handle.index) {
            control.history.close();
            if control.role == FormControlRole::TextInput {
                self.scroll_text(handle, 0.0, 0.0)?;
            }
        }
        Ok(())
    }
}
