//! Normalized input routing and retained form-control state.

use crate::focus_navigation::FocusStart;
use crate::text_caret::CaretMove;
use crate::text_entry::{
    self, EditKind, Replacement, SelectionState, TextEdit, TextEntry, TextHistory, TextKind,
};
use crate::{Engine, EngineError, NodeHandle};
use div_dom::{ElementTag, FormControlRole};
use std::cmp::Ordering;
use std::collections::{HashMap, HashSet};
use unicode_segmentation::UnicodeSegmentation;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EventPhase {
    Capture,
    Target,
    Bubble,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RouteStep {
    pub node: NodeHandle,
    pub phase: EventPhase,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EventRoute {
    pub target: NodeHandle,
    pub steps: Vec<RouteStep>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PointerEventKind {
    Down,
    Up,
    Move,
    Cancel,
}

/// A change of a pointer's capture, reported before the pointer event that
/// processed it, in order. The caller fires `lostpointercapture` or
/// `gotpointercapture` at the node.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CaptureChange {
    /// Capture ended. When the captor was removed from the document this is
    /// the root, which stands for the document.
    Lost(NodeHandle),
    Got(NodeHandle),
}

/// The mouse's pointer id, as in Chromium. The mouse is always an active
/// pointer: Chromium's `PointerEventFactory` registers it when created and
/// never removes it, so capturing it before its first event does nothing
/// rather than failing.
pub const MOUSE_POINTER_ID: u64 = 1;

/// Per-pointer state behind capture, as Chromium's `PointerEventManager`
/// keeps it: pending capture, the pointers it knows and their buttons.
#[derive(Debug)]
pub(crate) struct PointerStates {
    /// What `setPointerCapture` asked for; it becomes the active capture
    /// at the pointer's next event.
    pub(crate) pending_capture: HashMap<u64, NodeHandle>,
    /// Pointers whose active captor was removed from the document.
    pub(crate) lost_to_root: HashSet<u64>,
    /// The active pointers and their pressed buttons, as the DOM's
    /// `buttons` bits.
    pub(crate) buttons: HashMap<u64, u16>,
    /// Pointers whose hover target was removed from the document. Chromium
    /// sends a removed node no `pointerout`
    /// (`BoundaryEventDispatchTracksNodeRemoval`).
    pub(crate) hover_target_removed: HashSet<u64>,
}

impl Default for PointerStates {
    fn default() -> Self {
        Self {
            pending_capture: HashMap::new(),
            lost_to_root: HashSet::new(),
            buttons: HashMap::from([(MOUSE_POINTER_ID, 0)]),
            hover_target_removed: HashSet::new(),
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct PointerUpdate {
    pub target: Option<NodeHandle>,
    /// The pointer's target before this event, which receives `pointerout`
    /// when it differs from [`Self::target`].
    pub previous_target: Option<NodeHandle>,
    /// Capture changes processed before this event, in dispatch order.
    pub capture_changes: Vec<CaptureChange>,
    /// Nodes left by this pointer, from the former target toward the root.
    pub left: Vec<NodeHandle>,
    /// Nodes entered by this pointer, from the root toward the new target.
    pub entered: Vec<NodeHandle>,
    /// Candidate click target. The caller applies activation only when neither
    /// pointer-up nor click was canceled by an event listener.
    pub activation: Option<NodeHandle>,
    /// On an up, the node the pointer pressed, whether or not it is the
    /// target. `None` when no press is pending, as after another button's
    /// release consumed it.
    pub pressed: Option<NodeHandle>,
    /// Deferred range-control default action. The frontend applies this only
    /// after listeners have had an opportunity to prevent the pointer event.
    pub range_value: Option<(NodeHandle, f32)>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FocusOrigin {
    Pointer,
    Keyboard,
    /// Legacy name for focus requested by native code. No script is executed.
    Script,
    Accessibility,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TextDirection {
    Backward,
    Forward,
}

/// Direction of a retained text-control selection.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum SelectionDirection {
    None,
    Forward,
    Backward,
}
impl SelectionDirection {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::None => "none",
            Self::Forward => "forward",
            Self::Backward => "backward",
        }
    }
    fn normalized(self) -> Self {
        // The declared Linux/headless contract uses directional selections.
        match self {
            Self::None => Self::Forward,
            other => other,
        }
    }
}
/// Selection after replacing a native text-control range.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum RangeSelectionMode {
    Preserve,
    Select,
    Start,
    End,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TextUnit {
    Grapheme,
    Word,
    Line,
    Document,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EditCommand {
    Move {
        direction: TextDirection,
        unit: TextUnit,
        extend: bool,
    },
    Delete {
        direction: TextDirection,
        unit: TextUnit,
    },
    SelectAll,
    Undo,
    Redo,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ControlAdjustment {
    Previous,
    Next,
    PageBackward,
    PageForward,
    Minimum,
    Maximum,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ControlState {
    pub role: FormControlRole,
    pub disabled: bool,
    pub checked: bool,
    checked_dirty: bool,
    /// HTML's dirty value flag: the user or a program has set the live
    /// value, so the `value` attribute is only its default.
    pub(crate) value_dirty: bool,
    pub selected: bool,
    pub open: bool,
    pub indeterminate: bool,
    pub value: String,
    pub placeholder: String,
    pub selection_anchor: usize,
    pub selection_focus: usize,
    selection_direction: SelectionDirection,
    pub composition: Option<(usize, usize)>,
    pub min: f64,
    pub max: f64,
    pub step: f64,
    pub password: bool,
    pub(crate) native_intrinsic_sizing: bool,
    /// Standard author/theme operand retained before capture-only pseudo
    /// scrollbar hiding. Ordinary native controls leave this absent.
    pub(crate) intrinsic_capture_scrollbar_width: Option<div_style::ScrollbarWidth>,
    composition_original: Option<(String, usize, usize, SelectionDirection)>,
    pub(crate) history: TextHistory,
    /// Where a line wraps, the caret is at the end of the earlier line.
    pub(crate) caret_upstream: bool,
    /// The column that vertical caret moves keep to.
    pub(crate) caret_column: Option<f32>,
    last_committed_value: String,
    /// The parts of a date or time field that has been edited, and whether a
    /// program has set a value since.
    pub(crate) date_edit: Option<crate::date_fields::DateEdit>,
    pub(crate) date_outdated: bool,
    /// When the moving bar of a progress element started.
    pub(crate) moving_since: Option<f64>,
    pending_user_edit: bool,
    /// The authored `value`, which `value` returns to when its form is
    /// reset. The live value shares the `value` attribute with it.
    pub(crate) default_value: Option<String>,
    /// An option's authored `selected`, likewise.
    pub(crate) default_selected: bool,
    /// Whether the user, not a program, changed the value last, which
    /// `minlength` and `maxlength` ask.
    pub(crate) user_edited: bool,
    /// The application's own validation message, or empty.
    pub(crate) custom_validity: String,
}

impl ControlState {
    pub(crate) fn for_tag(tag: ElementTag) -> Option<Self> {
        let role = match tag {
            ElementTag::Button => FormControlRole::Button,
            ElementTag::Input => FormControlRole::TextInput,
            ElementTag::TextArea => FormControlRole::TextArea,
            ElementTag::Select => FormControlRole::Select,
            ElementTag::Option => FormControlRole::Option,
            ElementTag::OptGroup => FormControlRole::OptGroup,
            ElementTag::Meter => FormControlRole::Meter,
            ElementTag::Progress => FormControlRole::Progress,
            _ => return None,
        };
        Some(Self {
            role,
            disabled: false,
            checked: false,
            checked_dirty: false,
            value_dirty: false,
            selected: false,
            open: false,
            indeterminate: false,
            value: String::new(),
            placeholder: String::new(),
            selection_anchor: 0,
            selection_focus: 0,
            selection_direction: SelectionDirection::Forward,
            composition: None,
            min: 0.0,
            max: 100.0,
            step: 1.0,
            password: false,
            native_intrinsic_sizing: matches!(
                role,
                FormControlRole::TextInput | FormControlRole::TextArea
            ),
            intrinsic_capture_scrollbar_width: None,
            composition_original: None,
            history: TextHistory::default(),
            caret_upstream: false,
            caret_column: None,
            last_committed_value: String::new(),
            date_edit: None,
            date_outdated: false,
            moving_since: None,
            pending_user_edit: false,
            user_edited: false,
            custom_validity: String::new(),
            default_value: None,
            default_selected: false,
        })
    }

    pub fn selection(&self) -> (usize, usize) {
        ordered(self.selection_anchor, self.selection_focus)
    }

    pub fn selection_direction(&self) -> SelectionDirection {
        self.selection_direction
    }

    pub fn display_value(&self) -> String {
        if self.password {
            "•".repeat(self.value.graphemes(true).count())
        } else {
            self.value.clone()
        }
    }

    fn clamp_selection(&mut self) {
        self.selection_anchor = previous_boundary(&self.value, self.selection_anchor);
        self.selection_focus = previous_boundary(&self.value, self.selection_focus);
    }

    pub(crate) fn note_user_edit(&mut self, before: &str) {
        if before != self.value {
            self.value_dirty = true;
            self.pending_user_edit = true;
            self.user_edited = true;
        }
    }

    /// A range's value when nothing sets one.
    fn middle_value(&self) -> String {
        format_control_number(self.min + (self.max - self.min) / 2.0)
    }

    fn note_programmatic_value(&mut self) {
        self.date_outdated = true;
        if !self.pending_user_edit {
            self.last_committed_value = self.value.clone();
        }
    }

    pub(crate) fn selection_state(&self) -> SelectionState {
        (
            self.selection_anchor,
            self.selection_focus,
            self.selection_direction,
        )
    }

    pub(crate) fn select(&mut self, (anchor, focus, direction): SelectionState) {
        self.selection_anchor = anchor;
        self.selection_focus = focus;
        self.selection_direction = direction;
        self.caret_upstream = false;
        self.caret_column = None;
    }

    /// The value that the control's markup gives it, with the caret before it.
    pub(crate) fn set_default_text(&mut self, text: String) {
        self.value = text;
        self.note_programmatic_value();
        self.select((0, 0, SelectionDirection::Forward));
    }

    /// Select from `anchor` to `focus` for the user. No more typing joins the
    /// undo step before it.
    pub(crate) fn user_select(&mut self, anchor: usize, focus: usize) {
        let direction = if anchor > focus {
            SelectionDirection::Backward
        } else {
            SelectionDirection::Forward
        };
        self.select((anchor, focus, direction));
        self.history.close();
    }

    /// Replace a range as an edit of the user's, with the caret after it.
    /// Returns whether a deletion joined a deleted word's undo step.
    pub(crate) fn edit(&mut self, edit: &Replacement<'_>) -> bool {
        self.finish_composition();
        let before = self.selection_state();
        let caret = edit.at + edit.inserted.len();
        let after = (caret, caret, SelectionDirection::Forward);
        let joined = self.history.record(&self.value, edit, before, after);
        self.value
            .replace_range(edit.at..edit.at + edit.removed, edit.inserted);
        self.select(after);
        joined
    }

    fn update_composition(&mut self, replacement: &str) {
        if self.composition_original.is_none() {
            self.composition_original = Some((
                self.value.clone(),
                self.selection_anchor,
                self.selection_focus,
                self.selection_direction,
            ));
        }
        let (start, end) = self.composition.unwrap_or_else(|| self.selection());
        self.value.replace_range(start..end, replacement);
        let caret = start + replacement.len();
        self.select((caret, caret, SelectionDirection::Forward));
        self.composition = Some((start, caret));
    }

    /// End the composition and keep its text, as one undo step or as part of
    /// the typing before it.
    pub(crate) fn finish_composition(&mut self) {
        let composed = self.composition.take();
        let Some((original, anchor, focus, direction)) = self.composition_original.take() else {
            return;
        };
        let (start, end) = composed.unwrap_or((anchor.min(focus), anchor.min(focus)));
        if original != self.value {
            let inserted = self.value[start..end].to_owned();
            self.history.record(
                &original,
                &Replacement {
                    at: start,
                    removed: anchor.max(focus) - start,
                    inserted: &inserted,
                    kind: EditKind::Insert,
                    closes: true,
                },
                (anchor, focus, direction),
                self.selection_state(),
            );
        }
        self.history.close();
    }

    fn cancel_composition(&mut self) {
        if let Some((value, anchor, focus, direction)) = self.composition_original.take() {
            self.value = value;
            self.select((anchor, focus, direction));
        }
        self.composition = None;
    }

    pub(crate) fn clear_composition(&mut self) {
        self.composition = None;
        self.composition_original = None;
    }

    fn move_selection(&mut self, direction: TextDirection, unit: TextUnit, extend: bool) {
        self.finish_composition();
        let (start, end) = self.selection();
        let caret = if !extend && start != end && unit == TextUnit::Grapheme {
            match direction {
                TextDirection::Backward => start,
                TextDirection::Forward => end,
            }
        } else {
            move_boundary(
                &self.value,
                self.selection_focus,
                direction,
                unit,
                self.password,
            )
        };
        self.user_select(if extend { self.selection_anchor } else { caret }, caret);
    }

    fn delete(&mut self, direction: TextDirection, unit: TextUnit) -> TextEdit {
        let forward = direction == TextDirection::Forward;
        let (mut start, mut end) = self.selection();
        if start == end {
            let other = if unit == TextUnit::Word {
                text_entry::word_deletion(&self.value, start, forward, self.password)
            } else {
                move_boundary(&self.value, start, direction, unit, self.password)
            };
            (start, end) = ordered(start, other);
        }
        if start == end {
            return TextEdit::default();
        }
        let word = unit != TextUnit::Grapheme;
        let joined_word_deletion = self.edit(&Replacement {
            at: start,
            removed: end - start,
            inserted: "",
            kind: if forward {
                EditKind::DeleteForward { word }
            } else {
                EditKind::DeleteBackward { word }
            },
            closes: false,
        });
        TextEdit {
            edited: true,
            inserted: String::new(),
            joined_word_deletion,
        }
    }

    fn undo(&mut self) -> bool {
        self.finish_composition();
        let selection = self.history.undo(&mut self.value);
        selection.map(|selection| self.select(selection)).is_some()
    }

    fn redo(&mut self) -> bool {
        self.finish_composition();
        let selection = self.history.redo(&mut self.value);
        selection.map(|selection| self.select(selection)).is_some()
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ActivationResult {
    pub changed: Vec<NodeHandle>,
}

/// Owned state saved before a native checkable click. No document borrow
/// survives into application callbacks.
#[derive(Debug)]
pub struct CheckableActivation {
    target: NodeHandle,
    role: FormControlRole,
    checked: bool,
    indeterminate: bool,
    checked_radio: Option<NodeHandle>,
}

impl Engine {
    pub fn event_route(&self, target: NodeHandle) -> Result<EventRoute, EngineError> {
        self.resolve(target)?;
        let target = self.public_event_target(target);
        let mut path = vec![target];
        let mut current = target;
        while let Some(parent) = self.parent(current)? {
            path.push(parent);
            current = parent;
        }
        let mut steps = Vec::with_capacity(path.len() * 2);
        for node in path.iter().skip(1).rev() {
            steps.push(RouteStep {
                node: *node,
                phase: EventPhase::Capture,
            });
        }
        steps.push(RouteStep {
            node: target,
            phase: EventPhase::Target,
        });
        for node in path.iter().skip(1) {
            steps.push(RouteStep {
                node: *node,
                phase: EventPhase::Bubble,
            });
        }
        Ok(EventRoute { target, steps })
    }

    /// A pointer event with the buttons it implies: a down presses the
    /// primary button and every other kind releases all buttons. A caller
    /// that tracks chorded buttons uses [`Self::pointer_event_with_buttons`],
    /// so a second button's release stays a move.
    pub fn pointer_event(
        &mut self,
        pointer_id: u64,
        kind: PointerEventKind,
        x: f32,
        y: f32,
    ) -> Result<PointerUpdate, EngineError> {
        let buttons = u16::from(kind == PointerEventKind::Down);
        self.pointer_event_with_buttons(pointer_id, kind, x, y, buttons)
    }

    /// Route a pointer event at (x, y) for a pointer whose pressed buttons
    /// are now `buttons` (the DOM's bits). Pending capture is processed
    /// first; the event then goes to the captor, or else to the hit node,
    /// and hover boundaries are computed against that target. Capture is not
    /// released here: after dispatching an up or cancel the caller calls
    /// [`Self::end_pointer_capture`], then [`Self::pointer_rehover`].
    pub fn pointer_event_with_buttons(
        &mut self,
        pointer_id: u64,
        kind: PointerEventKind,
        x: f32,
        y: f32,
        buttons: u16,
    ) -> Result<PointerUpdate, EngineError> {
        if !x.is_finite() || !y.is_finite() {
            return Err(EngineError::InvalidInput(
                "pointer coordinates must be finite",
            ));
        }
        self.pointers.buttons.insert(pointer_id, buttons);
        let capture_changes = self.process_pending_capture(pointer_id);
        let mut update = self.route_pointer(pointer_id, x, y, kind == PointerEventKind::Cancel)?;
        update.capture_changes = capture_changes;
        let target = update.target;

        let range_target = match kind {
            PointerEventKind::Down => target,
            PointerEventKind::Move | PointerEventKind::Up => {
                self.active_pointers.get(&pointer_id).copied()
            }
            PointerEventKind::Cancel => None,
        };
        update.range_value = if let Some(range) = range_target {
            let is_range = self
                .controls
                .get(&range.index)
                .is_some_and(|control| control.role == FormControlRole::Range)
                && !self.is_disabled(range);
            let bounds = is_range.then(|| self.bounds(range)).transpose()?.flatten();
            bounds
                .filter(|bounds| bounds.width > 0.0)
                .map(|bounds| (range, ((x - bounds.x) / bounds.width).clamp(0.0, 1.0)))
        } else {
            None
        };
        update.activation = match kind {
            PointerEventKind::Down => {
                // As in Blink's `Document::UpdateActiveState`, the pressed
                // element becomes active even when it is disabled; only its
                // activation on release checks the disabled state.
                if let Some(target) = target {
                    self.active_pointers.insert(pointer_id, target);
                    self.active_chains.insert(pointer_id, target);
                    self.window_focus.released = None;
                    // Set before `pointerdown` and `mousedown`, so it holds
                    // even when they are cancelled.
                    self.mouse_press_node = Some(target);
                    self.focus_start = Some(FocusStart::Node(target));
                }
                None
            }
            PointerEventKind::Up => {
                update.pressed = self.active_pointers.remove(&pointer_id);
                self.active_chains.remove(&pointer_id);
                update
                    .pressed
                    .filter(|pressed| Some(*pressed) == target && !self.is_disabled(*pressed))
            }
            PointerEventKind::Cancel => {
                self.active_pointers.remove(&pointer_id);
                self.active_chains.remove(&pointer_id);
                None
            }
            PointerEventKind::Move => None,
        };
        // A press, release or cancel changes `:active`.
        if kind != PointerEventKind::Move {
            self.note_selector_state_change();
        }
        Ok(update)
    }

    /// The target and hover boundaries for `pointer_id` at (x, y): its
    /// captor, or the hit node. `clear` forgets the hover path, as a cancel
    /// does.
    fn route_pointer(
        &mut self,
        pointer_id: u64,
        x: f32,
        y: f32,
        clear: bool,
    ) -> Result<PointerUpdate, EngineError> {
        let target = if let Some(captured) = self.pointer_capture(pointer_id) {
            Some(captured)
        } else {
            self.hit_test(x, y)?
        };
        let new_path = target
            .map(|node| self.path_to_root(node))
            .transpose()?
            .unwrap_or_default();
        let old_path = self
            .hover_paths
            .get(&pointer_id)
            .cloned()
            .unwrap_or_default();
        let common = common_root_suffix(&old_path, &new_path);
        let left = old_path[..old_path.len().saturating_sub(common)].to_vec();
        let mut entered = new_path[..new_path.len().saturating_sub(common)].to_vec();
        entered.reverse();
        if clear {
            self.hover_paths.remove(&pointer_id);
        } else {
            self.hover_paths.insert(pointer_id, new_path);
        }
        let previous_target = if self.pointers.hover_target_removed.remove(&pointer_id) {
            None
        } else {
            old_path.first().copied()
        };
        // `:hover` follows the hover path.
        if !left.is_empty() || !entered.is_empty() {
            self.note_selector_state_change();
        }
        Ok(PointerUpdate {
            target,
            previous_target,
            capture_changes: Vec::new(),
            left,
            entered,
            activation: None,
            pressed: None,
            range_value: None,
        })
    }

    /// Make pending capture active, as Chromium's `PointerEventManager::
    /// ProcessPendingPointerCapture` does before each pointer event.
    fn process_pending_capture(&mut self, pointer_id: u64) -> Vec<CaptureChange> {
        let mut changes = Vec::new();
        if self.pointers.lost_to_root.remove(&pointer_id) {
            changes.push(CaptureChange::Lost(self.root()));
        }
        let active = self.pointer_capture.get(&pointer_id).copied();
        let pending = self.pointers.pending_capture.get(&pointer_id).copied();
        if active != pending {
            if let Some(active) = active {
                changes.push(CaptureChange::Lost(active));
            }
            if let Some(pending) = pending {
                changes.push(CaptureChange::Got(pending));
                self.pointer_capture.insert(pointer_id, pending);
            } else {
                self.pointer_capture.remove(&pointer_id);
            }
        }
        changes
    }

    /// Release `pointer_id`'s capture after its up or cancel was dispatched
    /// (implicit release) and report the `lostpointercapture` to fire.
    pub fn end_pointer_capture(&mut self, pointer_id: u64) -> Vec<CaptureChange> {
        self.pointers.pending_capture.remove(&pointer_id);
        self.process_pending_capture(pointer_id)
    }

    /// Hit-test `pointer_id` again after capture ended, as Chromium does on
    /// a pointer-up that released capture, and report the boundaries crossed
    /// from the former captor to the node under the pointer.
    pub fn pointer_rehover(
        &mut self,
        pointer_id: u64,
        x: f32,
        y: f32,
    ) -> Result<PointerUpdate, EngineError> {
        if !x.is_finite() || !y.is_finite() {
            return Err(EngineError::InvalidInput(
                "pointer coordinates must be finite",
            ));
        }
        self.route_pointer(pointer_id, x, y, false)
    }

    /// Forget a pointer that is no longer active, such as a lifted touch.
    /// Its hover path is not reported; call [`Self::pointer_leave`] first.
    /// The mouse stays active, with no buttons pressed.
    pub fn forget_pointer(&mut self, pointer_id: u64) {
        if pointer_id == MOUSE_POINTER_ID {
            self.pointers.buttons.insert(pointer_id, 0);
        } else {
            self.pointers.buttons.remove(&pointer_id);
        }
        self.pointers.pending_capture.remove(&pointer_id);
        self.pointers.lost_to_root.remove(&pointer_id);
        self.pointers.hover_target_removed.remove(&pointer_id);
        self.pointer_capture.remove(&pointer_id);
        self.active_pointers.remove(&pointer_id);
        self.active_chains.remove(&pointer_id);
        self.hover_paths.remove(&pointer_id);
        self.note_selector_state_change();
    }

    /// The point (x, y) in `handle`'s padding box, through its transforms,
    /// as `MouseEvent.offsetX` and `offsetY`. A node without a box, or whose
    /// transform cannot be inverted, gets the point unchanged.
    pub fn local_point(
        &mut self,
        handle: NodeHandle,
        x: f32,
        y: f32,
    ) -> Result<(f32, f32), EngineError> {
        let node = self.resolve(handle)?;
        if !self.node_is_connected(node) {
            return Ok((x, y));
        }
        self.update()?;
        let Some(inverse) = self
            .fragment_box_worlds
            .get(&node)
            .and_then(|world| world.inverse())
        else {
            return Ok((x, y));
        };
        let (border_left, border_top) = self
            .reveal_fragment(node)
            .map(|fragment| (fragment.border.left.to_f32(), fragment.border.top.to_f32()))
            .unwrap_or_default();
        let (x, y) = self.device_point(x, y);
        let (local_x, local_y) = inverse.project_point(x, y);
        let css = |value: f32| self.css_px(f64::from(value)) as f32;
        Ok((css(local_x - border_left), css(local_y - border_top)))
    }

    /// The pointer left the window. As in Blink's
    /// `EventHandler::HandleMouseLeaveEvent`, nothing is hit-tested: the
    /// pointer's whole hover path is left, from the former target toward the
    /// root, and loses `:hover`. There is no target, so no pointer event
    /// other than the boundary events is dispatched. The pressed target and
    /// pointer capture are kept: a leave is not a cancel, and a later
    /// pointer-up still ends the press.
    pub fn pointer_leave(&mut self, pointer_id: u64) -> PointerUpdate {
        self.note_selector_state_change();
        let left = self.hover_paths.remove(&pointer_id).unwrap_or_default();
        let previous_target = if self.pointers.hover_target_removed.remove(&pointer_id) {
            None
        } else {
            left.first().copied()
        };
        PointerUpdate {
            target: None,
            previous_target,
            capture_changes: Vec::new(),
            left,
            entered: Vec::new(),
            activation: None,
            pressed: None,
            range_value: None,
        }
    }

    /// Validate whether native focus can be requested without changing state.
    /// A scroller's focusability reads the latest layout: update first.
    pub fn can_focus(&self, handle: NodeHandle) -> Result<bool, EngineError> {
        self.resolve(handle)?;
        Ok(self.is_focusable(handle))
    }

    pub fn focus_with_origin(
        &mut self,
        handle: NodeHandle,
        origin: FocusOrigin,
    ) -> Result<Option<NodeHandle>, EngineError> {
        // Only a scroller rule, which reads layout, can make an element
        // without focus semantics focusable.
        if self.resolve(handle).is_ok() && !self.has_focus_semantics(handle) {
            self.update()?;
        }
        if !self.can_focus(handle)?
            || (matches!(origin, FocusOrigin::Pointer) && !self.is_mouse_focusable(handle))
        {
            return Err(EngineError::NotFocusable);
        }
        self.focus_start = Some(FocusStart::Node(handle));
        let previous = self.focused;
        if previous != Some(handle) {
            if let Some(previous) = previous {
                if let Ok(node) = self.resolve(previous) {
                    self.write_engine_attribute(node, "data-divui-focused", None);
                }
            }
            self.focused = Some(handle);
            self.enter_date_field(handle, false)?;
            self.note_selector_state_change();
            match origin {
                FocusOrigin::Pointer => {
                    self.last_focus_from_pointer = true;
                    self.had_keyboard_event = false;
                }
                FocusOrigin::Keyboard | FocusOrigin::Accessibility => {
                    self.last_focus_from_pointer = false;
                }
                // As Blink's script focus, native focus keeps the last
                // focus type, so it is visible after keyboard focus and
                // hidden after pointer focus.
                FocusOrigin::Script => {}
            }
            if let Some(node) = self
                .resolve(handle)
                .ok()
                .filter(|_| self.has_window_focus())
            {
                self.write_engine_attribute(node, "data-divui-focused", Some(""));
            }
            self.dirty.paint = true;
            self.paint_changes.unattributed = true;
            self.mark_dirty(div_style::InvalidationClass::Accessibility);
        }
        Ok(previous)
    }

    /// Whether the focused element matches `:focus-visible`, as Blink's
    /// `SelectorChecker::MatchesFocusVisiblePseudoClass`: it does when the
    /// element takes text input, when the last focus change was not from a
    /// pointer, or when a key went down after it.
    pub fn focus_visible(&self) -> bool {
        self.focused.is_some_and(|focused| {
            self.may_trigger_virtual_keyboard(focused)
                || !self.last_focus_from_pointer
                || self.had_keyboard_event
        })
    }

    /// Record a key press for `:focus-visible`, as Blink's
    /// `Document::SetHadKeyboardEvent` on key down. Pointer focus on another
    /// element clears it.
    pub fn note_keyboard_event(&mut self) {
        if !self.had_keyboard_event {
            self.had_keyboard_event = true;
            // A pointer-focused element can now match `:focus-visible`.
            self.note_selector_state_change();
        }
    }

    /// Blink's `MayTriggerVirtualKeyboard`: a textarea, or an input whose
    /// type is a text field (text, search, email, password, tel, url,
    /// number, or an unknown type). Read-only fields count.
    fn may_trigger_virtual_keyboard(&self, handle: NodeHandle) -> bool {
        match self.controls.get(&handle.index).map(|control| control.role) {
            Some(FormControlRole::TextArea) => true,
            Some(FormControlRole::TextInput) => !self
                .attribute(handle, "type")
                .ok()
                .flatten()
                .is_some_and(|kind| {
                    ["hidden", "image", "time", "month", "week", "datetime-local"]
                        .iter()
                        .any(|other| kind.eq_ignore_ascii_case(other))
                }),
            _ => false,
        }
    }

    pub fn advance_focus(&mut self, direction: i32) -> Result<Option<NodeHandle>, EngineError> {
        // Scrollers' focusability follows layout.
        self.update()?;
        let next = self.next_focus_target(direction)?;
        if let Some(next) = next {
            self.focus_with_origin(next, FocusOrigin::Keyboard)?;
        }
        Ok(next)
    }

    /// Choose a sequential focus target without mutating focus. Native frontends
    /// release their engine borrow before delivering the intervening blur event.
    /// Scrollers' focusability reads the latest layout: update first.
    pub fn next_focus_target(&self, direction: i32) -> Result<Option<NodeHandle>, EngineError> {
        if direction != -1 && direction != 1 {
            return Err(EngineError::InvalidInput("focus direction must be -1 or 1"));
        }
        let candidates = self.focus_candidates()?;
        if candidates.is_empty() {
            return Ok(None);
        }
        // Navigation starts from the focused element, else from the
        // sequential focus navigation starting point.
        let start_node = match self.focus_start {
            Some(FocusStart::Node(node)) if self.focused.is_none() => Some(node),
            _ => None,
        };
        let current = self
            .focused
            .or(start_node)
            .and_then(|anchor| candidates.iter().position(|node| *node == anchor));
        if current.is_none() && (self.focused.is_some() || self.focus_start.is_some()) {
            let eligible: std::collections::HashSet<_> = candidates.iter().copied().collect();
            let mut document_order = Vec::new();
            self.collect_focus_document_order(
                self.inert_scope().unwrap_or_else(|| self.root()),
                &mut document_order,
            )?;
            // A node that is not in the order, as Blink's tabindex -1 start,
            // goes on in tree order.
            let anchor = match self.focused {
                Some(focused) => document_order
                    .iter()
                    .position(|node| *node == focused)
                    .map(|index| (index, true)),
                None => self.focus_start_anchor(&document_order),
            };
            if let Some((index, after)) = anchor {
                let next = if direction == 1 {
                    document_order[index + usize::from(after)..]
                        .iter()
                        .find(|node| eligible.contains(*node))
                } else {
                    document_order[..index]
                        .iter()
                        .rev()
                        .find(|node| eligible.contains(*node))
                };
                if let Some(next) = next {
                    return Ok(Some(*next));
                }
            }
        }
        let index = match (current, direction) {
            (Some(index), 1) => (index + 1) % candidates.len(),
            (Some(index), -1) => (index + candidates.len() - 1) % candidates.len(),
            (None, 1) => 0,
            (None, -1) => candidates.len() - 1,
            _ => unreachable!(),
        };
        let next = candidates[index];
        Ok(Some(next))
    }

    pub fn set_modal_root(&mut self, root: Option<NodeHandle>) -> Result<(), EngineError> {
        let next = self.prepare_modal_focus(root)?;
        if self.focused != next {
            if let Some(previous) = self.focused {
                self.blur(previous)?;
            }
            if let Some(next) = next {
                self.focus_with_origin(next, FocusOrigin::Keyboard)?;
            }
        }
        Ok(())
    }

    pub fn modal_root(&self) -> Option<NodeHandle> {
        self.modal_root
    }

    /// Change modal containment and choose its focus target without moving
    /// focus. Frontends deliver composition/blur callbacks before that move.
    pub fn prepare_modal_focus(
        &mut self,
        root: Option<NodeHandle>,
    ) -> Result<Option<NodeHandle>, EngineError> {
        if let Some(root) = root {
            self.resolve(root)?;
        }
        if self.modal_root != root {
            self.mark_dirty(div_style::InvalidationClass::Accessibility);
        }
        let next = match root {
            Some(root) => {
                if self.modal_root != Some(root) {
                    self.focus_before_modal = self.focused;
                }
                self.modal_root = Some(root);
                if self
                    .focused
                    .is_none_or(|focused| !self.is_inside_modal(focused))
                {
                    self.focus_candidates()?.into_iter().next()
                } else {
                    self.focused
                }
            }
            None => {
                if self.modal_root.is_none() {
                    return Ok(self.focused);
                }
                self.modal_root = None;
                self.focus_before_modal
                    .take()
                    .filter(|node| self.is_focusable(*node))
            }
        };
        Ok(next)
    }

    pub fn control_state(&self, handle: NodeHandle) -> Result<Option<&ControlState>, EngineError> {
        self.resolve(handle)?;
        Ok(self.controls.get(&handle.index))
    }

    pub fn set_control_value(
        &mut self,
        handle: NodeHandle,
        value: impl Into<String>,
    ) -> Result<(), EngineError> {
        let node = self.resolve(handle)?;
        let value = self.sanitized_value(handle, value.into())?;
        let control = self
            .controls
            .get_mut(&handle.index)
            .ok_or(EngineError::NotAControl)?;
        control.value_dirty = true;
        control.user_edited = false;
        if control.value == value {
            control.note_programmatic_value();
            return Ok(());
        }
        control.value = value.clone();
        control.note_programmatic_value();
        control.select((value.len(), value.len(), SelectionDirection::Forward));
        control.clear_composition();
        control.history.outdate();
        self.publish_control_value(node, value);
        self.sync_selection_attributes(handle);
        self.mark_dirty(div_style::InvalidationClass::Intrinsic);
        self.keep_text_scroll_in_range(handle)
    }

    /// Give a control its default value back, as resetting its form does:
    /// the authored one, else empty, or a range's midpoint. Any edit in
    /// progress is over, so no `change` follows for it.
    pub(crate) fn reset_control_value(&mut self, handle: NodeHandle) -> Result<(), EngineError> {
        let default = self.default_text(handle)?;
        let authored = self.controls[&handle.index].default_value.is_some();
        self.set_control_value(handle, default.clone().unwrap_or_default())?;
        let control = self
            .controls
            .get_mut(&handle.index)
            .ok_or(EngineError::NotAControl)?;
        if default.is_none() && control.role == FormControlRole::Range {
            control.value = control.middle_value();
        }
        control.last_committed_value = control.value.clone();
        control.pending_user_edit = false;
        control.value_dirty = false;
        if !authored && control.role != FormControlRole::TextArea {
            let node = self.resolve(handle)?;
            self.write_engine_attribute(node, "value", None);
        }
        Ok(())
    }

    /// Give a checkbox or radio its authored `checked` back.
    pub(crate) fn reset_checkedness(&mut self, handle: NodeHandle) -> Result<(), EngineError> {
        let checked = self.attribute(handle, "checked")?.is_some();
        self.change_checked_state(handle, checked, false)?;
        Ok(())
    }

    /// Let the `checked` attribute drive the control again.
    pub(crate) fn clean_checkedness(&mut self, handle: NodeHandle) {
        if let Some(control) = self.controls.get_mut(&handle.index) {
            control.checked_dirty = false;
        }
    }

    /// Commit user text edits before the frontend delivers a native `change`
    /// notification. Reset first so callbacks cannot commit the same edit twice.
    pub fn commit_text_edit(&mut self, handle: NodeHandle) -> Result<bool, EngineError> {
        self.resolve(handle)?;
        let Some(control) = self.controls.get_mut(&handle.index) else {
            return Ok(false);
        };
        if !is_editable_role(control.role) {
            return Ok(false);
        }
        let changed = control.pending_user_edit && control.value != control.last_committed_value;
        control.last_committed_value = control.value.clone();
        control.pending_user_edit = false;
        Ok(changed)
    }

    pub fn set_selection(
        &mut self,
        handle: NodeHandle,
        anchor: usize,
        focus: usize,
    ) -> Result<(), EngineError> {
        self.resolve(handle)?;
        let control = self
            .controls
            .get_mut(&handle.index)
            .ok_or(EngineError::NotEditable)?;
        if !is_editable_role(control.role) {
            return Err(EngineError::NotEditable);
        }
        if anchor > control.value.len() || focus > control.value.len() {
            return Err(EngineError::InvalidSelection);
        }
        control.finish_composition();
        control.user_select(anchor, focus);
        control.clamp_selection();
        self.sync_selection_attributes(handle);
        self.mark_dirty(div_style::InvalidationClass::Paint);
        Ok(())
    }

    /// Set a selection with UTF-8 byte offsets and explicit direction.
    /// The end is clamped to the value; a start beyond it collapses at the end.
    /// Code-point splits are errors; grapheme-internal scalar boundaries remain valid.
    pub fn set_selection_range(
        &mut self,
        handle: NodeHandle,
        start: usize,
        end: usize,
        direction: SelectionDirection,
    ) -> Result<(), EngineError> {
        self.resolve(handle)?;
        let control = self
            .controls
            .get_mut(&handle.index)
            .ok_or(EngineError::NotEditable)?;
        if !is_editable_role(control.role) {
            return Err(EngineError::NotEditable);
        }
        let end = end.min(control.value.len());
        let start = start.min(end);
        if !control.value.is_char_boundary(start) || !control.value.is_char_boundary(end) {
            return Err(EngineError::InvalidSelection);
        }
        control.finish_composition();
        control.history.close();
        let direction = direction.normalized();
        control.select(if direction == SelectionDirection::Backward {
            (end, start, direction)
        } else {
            (start, end, direction)
        });
        self.sync_selection_attributes(handle);
        self.mark_dirty(div_style::InvalidationClass::Paint);
        Ok(())
    }

    /// Whether user text input may modify this control. Native application
    /// value setters and selection queries remain available for read-only controls.
    pub fn can_edit_text(&self, handle: NodeHandle) -> Result<bool, EngineError> {
        let node = self.resolve(handle)?;
        Ok(self.controls.get(&handle.index).is_some_and(|control| {
            !self.is_disabled(handle)
                && is_editable_role(control.role)
                && self.document.attribute(node, "readonly").is_none()
        }))
    }

    /// Enter text at the selection as the user types it: [`Self::enter_text`].
    pub fn insert_text(&mut self, handle: NodeHandle, text: &str) -> Result<(), EngineError> {
        self.enter_text(handle, text, TextEntry::Typed).map(|_| ())
    }

    /// Replace the selection with text that a user enters, as far as the
    /// control takes it: a single line has no line breaks, a number field only
    /// a number's characters, and `maxlength` limits the length in UTF-16
    /// units.
    pub fn enter_text(
        &mut self,
        handle: NodeHandle,
        text: &str,
        entry: TextEntry,
    ) -> Result<TextEdit, EngineError> {
        if !self.can_edit_text(handle)? {
            return Err(EngineError::NotEditable);
        }
        let kind = self.text_kind(handle)?;
        let limit = self.text_limit(handle)?;
        let control = self
            .controls
            .get_mut(&handle.index)
            .ok_or(EngineError::NotEditable)?;
        control.finish_composition();
        let (start, end) = control.selection();
        let (left, right) = (&control.value[..start], &control.value[end..]);
        let accepted = kind.accept(text, entry, left, right);
        let inserted = text_entry::fitting(&accepted, limit, [left, right]).to_owned();
        if inserted.is_empty() && start == end {
            return Ok(TextEdit::default());
        }
        // After text goes in behind a newline that ends the value, the next
        // key starts an undo step of its own.
        let after_last_newline =
            right.is_empty() && left.ends_with('\n') && !inserted.starts_with('\n');
        let before = control.value.clone();
        control.edit(&Replacement {
            at: start,
            removed: end - start,
            inserted: &inserted,
            kind: match entry {
                TextEntry::Pasted => EditKind::Single,
                TextEntry::Typed | TextEntry::LineBreak => EditKind::Insert,
            },
            closes: after_last_newline,
        });
        control.note_user_edit(&before);
        self.publish_text_edit(handle)?;
        Ok(TextEdit {
            edited: true,
            inserted,
            joined_word_deletion: false,
        })
    }

    pub fn edit_text(
        &mut self,
        handle: NodeHandle,
        command: EditCommand,
    ) -> Result<(), EngineError> {
        self.edit_text_with_result(handle, command).map(|_| ())
    }

    /// [`Self::edit_text`], with what it changed.
    pub fn edit_text_with_result(
        &mut self,
        handle: NodeHandle,
        command: EditCommand,
    ) -> Result<TextEdit, EngineError> {
        self.resolve(handle)?;
        if !matches!(command, EditCommand::Move { .. } | EditCommand::SelectAll)
            && !self.can_edit_text(handle)?
        {
            return Err(EngineError::NotEditable);
        }
        if self.is_disabled(handle) {
            return Err(EngineError::NotEditable);
        }
        if let EditCommand::Move {
            direction,
            unit: TextUnit::Line,
            extend,
        } = command
        {
            let edge = match direction {
                TextDirection::Backward => CaretMove::LineStart,
                TextDirection::Forward => CaretMove::LineEnd,
            };
            if self.move_caret(handle, edge, extend)?.is_some() {
                return Ok(TextEdit::default());
            }
        }
        self.text_entry.forget_press();
        let control = self
            .controls
            .get_mut(&handle.index)
            .ok_or(EngineError::NotEditable)?;
        if !is_editable_role(control.role) {
            return Err(EngineError::NotEditable);
        }
        control.finish_composition();
        let before = control.value.clone();
        let stepped = |edited: bool| TextEdit {
            edited,
            ..TextEdit::default()
        };
        let edit = match command {
            EditCommand::Move {
                direction,
                unit,
                extend,
            } => {
                control.move_selection(direction, unit, extend);
                TextEdit::default()
            }
            EditCommand::Delete { direction, unit } => control.delete(direction, unit),
            EditCommand::SelectAll => {
                control.user_select(0, control.value.len());
                TextEdit::default()
            }
            EditCommand::Undo => stepped(control.undo()),
            EditCommand::Redo => stepped(control.redo()),
        };
        control.note_user_edit(&before);
        if edit.edited {
            self.publish_text_edit(handle)?;
        } else {
            self.sync_selection_attributes(handle);
            self.mark_dirty(div_style::InvalidationClass::Paint);
        }
        Ok(edit)
    }

    /// Delete the selection as a cut does, in an undo step of its own.
    pub fn cut_text(&mut self, handle: NodeHandle) -> Result<TextEdit, EngineError> {
        if !self.can_edit_text(handle)? {
            return Err(EngineError::NotEditable);
        }
        let control = self
            .controls
            .get_mut(&handle.index)
            .ok_or(EngineError::NotEditable)?;
        let (start, end) = control.selection();
        if start == end {
            return Ok(TextEdit::default());
        }
        let before = control.value.clone();
        control.edit(&Replacement {
            at: start,
            removed: end - start,
            inserted: "",
            kind: EditKind::Single,
            closes: true,
        });
        control.note_user_edit(&before);
        self.publish_text_edit(handle)?;
        Ok(TextEdit {
            edited: true,
            ..TextEdit::default()
        })
    }

    /// Whether [`EditCommand::Undo`] and [`EditCommand::Redo`] have a step.
    pub fn text_history(&self, handle: NodeHandle) -> Result<(bool, bool), EngineError> {
        Ok(self
            .control_state(handle)?
            .map_or((false, false), |control| {
                (control.history.can_undo(), control.history.can_redo())
            }))
    }

    /// Show a control's value and selection after an edit.
    pub(crate) fn publish_text_edit(&mut self, handle: NodeHandle) -> Result<(), EngineError> {
        self.text_entry.forget_press();
        let node = self.resolve(handle)?;
        let value = self.controls[&handle.index].value.clone();
        self.publish_control_value(node, value);
        self.sync_selection_attributes(handle);
        self.mark_dirty(div_style::InvalidationClass::Intrinsic);
        Ok(())
    }

    pub fn update_composition(
        &mut self,
        handle: NodeHandle,
        text: &str,
    ) -> Result<(), EngineError> {
        if !self.can_edit_text(handle)? {
            return Err(EngineError::NotEditable);
        }
        let one_line;
        let text = if self.text_kind(handle)? == TextKind::MultiLine {
            text
        } else {
            one_line = text.replace(['\r', '\n'], "");
            one_line.as_str()
        };
        let value = {
            let control = self
                .controls
                .get_mut(&handle.index)
                .ok_or(EngineError::NotEditable)?;
            control.update_composition(text);
            control.value.clone()
        };
        let node = self.resolve(handle)?;
        self.publish_control_value(node, value);
        self.sync_selection_attributes(handle);
        self.mark_dirty(div_style::InvalidationClass::Intrinsic);
        Ok(())
    }

    pub fn finish_composition(&mut self, handle: NodeHandle) -> Result<(), EngineError> {
        self.resolve(handle)?;
        let control = self
            .controls
            .get_mut(&handle.index)
            .ok_or(EngineError::NotEditable)?;
        control.finish_composition();
        self.sync_selection_attributes(handle);
        self.mark_dirty(div_style::InvalidationClass::Paint);
        Ok(())
    }

    /// Replace the preedit range with the final text as one undoable edit,
    /// as far as the control takes the text. Returns the text that went in.
    pub fn commit_composition(
        &mut self,
        handle: NodeHandle,
        text: &str,
    ) -> Result<String, EngineError> {
        let kind = self.text_kind(handle)?;
        let limit = self.text_limit(handle)?;
        let control = self
            .control_state(handle)?
            .ok_or(EngineError::NotEditable)?;
        let before = control
            .composition_original
            .as_ref()
            .map_or_else(|| control.value.clone(), |(value, ..)| value.clone());
        let (start, end) = control.composition.unwrap_or_else(|| control.selection());
        let (left, right) = (&control.value[..start], &control.value[end..]);
        let accepted = kind.accept(text, TextEntry::Typed, left, right);
        let inserted = text_entry::fitting(&accepted, limit, [left, right]).to_owned();
        // The caret goes after the whole text, or as far as the value reaches
        // when the control took only a part.
        let caret = start + accepted.len();
        self.update_composition(handle, &inserted)?;
        self.finish_composition(handle)?;
        let control = self
            .controls
            .get_mut(&handle.index)
            .ok_or(EngineError::NotEditable)?;
        control.note_user_edit(&before);
        if inserted != accepted {
            let caret = scalar_boundary(&control.value, caret);
            control.select((caret, caret, SelectionDirection::Forward));
            self.sync_selection_attributes(handle);
        }
        Ok(inserted)
    }

    /// Restore the value and selection from before the first preedit update.
    pub fn cancel_composition(&mut self, handle: NodeHandle) -> Result<(), EngineError> {
        let node = self.resolve(handle)?;
        let control = self
            .controls
            .get_mut(&handle.index)
            .ok_or(EngineError::NotEditable)?;
        let before = control.value.clone();
        control.cancel_composition();
        let changed = before != control.value;
        let value = control.value.clone();
        self.publish_control_value(node, value);
        self.sync_selection_attributes(handle);
        self.mark_dirty(if changed {
            div_style::InvalidationClass::Intrinsic
        } else {
            div_style::InvalidationClass::Paint
        });
        Ok(())
    }

    #[doc(hidden)]
    pub fn begin_checkable_activation(
        &mut self,
        target: NodeHandle,
    ) -> Result<Option<CheckableActivation>, EngineError> {
        self.resolve(target)?;
        let Some(control) = self.controls.get(&target.index) else {
            return Ok(None);
        };
        if !matches!(
            control.role,
            FormControlRole::Checkbox | FormControlRole::Radio
        ) {
            return Ok(None);
        }
        let role = control.role;
        let checked = control.checked;
        let indeterminate = control.indeterminate;
        let checked_radio = if role == FormControlRole::Radio {
            self.radio_group_members(target)?
                .into_iter()
                .find(|peer| self.controls[&peer.index].checked)
        } else {
            None
        };
        self.change_checked_state(
            target,
            if role == FormControlRole::Checkbox {
                !checked
            } else {
                true
            },
            true,
        )?;
        if role == FormControlRole::Checkbox {
            self.set_indeterminate(target, false)?;
        }
        Ok(Some(CheckableActivation {
            target,
            role,
            checked,
            indeterminate,
            checked_radio,
        }))
    }

    #[doc(hidden)]
    pub fn finish_checkable_activation(
        &mut self,
        state: CheckableActivation,
        canceled: bool,
    ) -> Result<bool, EngineError> {
        match self.resolve(state.target) {
            Err(EngineError::StaleHandle) => return Ok(false),
            Err(error) => return Err(error),
            Ok(_) => {}
        }
        if canceled {
            if state.role == FormControlRole::Checkbox {
                self.set_indeterminate(state.target, state.indeterminate)?;
                self.change_checked_state(state.target, state.checked, true)?;
            } else if let Some(previous) = state.checked_radio {
                // Restoration follows the previous radio's current group.
                // A detached target can therefore remain checked independently.
                if self.resolve(previous).is_ok()
                    && self
                        .controls
                        .get(&previous.index)
                        .is_some_and(|c| c.role == FormControlRole::Radio)
                    && self.form_owner(previous)? == self.form_owner(state.target)?
                    && self.attribute(previous, "name")?.unwrap_or_default()
                        == self.attribute(state.target, "name")?.unwrap_or_default()
                {
                    self.change_checked_state(previous, true, true)?;
                }
            } else {
                self.change_checked_state(state.target, false, true)?;
            }
            return Ok(false);
        }
        if !self.is_connected(state.target)? {
            return Ok(false);
        }
        let Some(control) = self.controls.get(&state.target.index) else {
            return Ok(false);
        };
        Ok(match state.role {
            FormControlRole::Checkbox => true,
            FormControlRole::Radio => control.checked != state.checked && control.checked,
            _ => false,
        })
    }

    pub fn activate(&mut self, handle: NodeHandle) -> Result<ActivationResult, EngineError> {
        let node = self.resolve(handle)?;
        if self.scroll_buttons.bindings.contains_key(&handle) {
            return self.activate_scroll_button(handle);
        }
        if self.is_disabled(handle) {
            return Ok(ActivationResult { changed: vec![] });
        }
        let Some(role) = self.controls.get(&handle.index).map(|state| state.role) else {
            if self.document.node(node).tag == ElementTag::Summary {
                if let Some(details) = self.parent(handle)? {
                    if self.element_tag(details)? == ElementTag::Details {
                        let open = self.attribute(details, "open")?.is_none();
                        if open {
                            self.set_attribute(details, "open", "")?;
                        } else {
                            self.remove_attribute(details, "open")?;
                        }
                        return Ok(ActivationResult {
                            changed: vec![details],
                        });
                    }
                }
            }
            return Ok(ActivationResult { changed: vec![] });
        };

        let mut changed = Vec::new();
        match role {
            FormControlRole::Checkbox => {
                let checked = !self.controls[&handle.index].checked;
                self.set_checked_internal(handle, checked);
                self.set_indeterminate(handle, false)?;
                changed.push(handle);
            }
            FormControlRole::Radio => {
                changed.extend(self.change_checked_state(handle, true, true)?);
            }
            FormControlRole::Select => {
                let open = {
                    let control = self.controls.get_mut(&handle.index).expect("role exists");
                    control.open = !control.open;
                    control.open
                };
                self.sync_bool_attribute(handle, "open", open);
                changed.push(handle);
            }
            FormControlRole::Option => {
                let mut ancestor = self.parent(handle)?;
                while let Some(node) = ancestor {
                    if self
                        .controls
                        .get(&node.index)
                        .is_some_and(|state| state.role == FormControlRole::Select)
                    {
                        let value = self
                            .attribute(handle, "value")?
                            .map(str::to_owned)
                            .unwrap_or_default();
                        self.set_control_value(node, value)?;
                        if let Some(select) = self.controls.get_mut(&node.index) {
                            select.open = false;
                        }
                        self.sync_bool_attribute(node, "open", false);
                        changed.extend([handle, node]);
                        break;
                    }
                    ancestor = self.parent(node)?;
                }
            }
            _ => {}
        }
        if !changed.is_empty() {
            self.mark_dirty(div_style::InvalidationClass::Paint);
        }
        Ok(ActivationResult { changed })
    }

    /// Return the next focusable radio for native keyboard navigation.
    /// Navigation includes unnamed radios, whose checked states remain independent.
    /// This query changes no selection, focus, layout or event state.
    pub fn radio_keyboard_target(
        &self,
        handle: NodeHandle,
        forward: bool,
    ) -> Result<Option<NodeHandle>, EngineError> {
        self.resolve(handle)?;
        if !self
            .controls
            .get(&handle.index)
            .is_some_and(|state| state.role == FormControlRole::Radio)
        {
            return Err(EngineError::NotAControl);
        }
        if !self.is_focusable(handle) {
            return Ok(None);
        }
        let name = self.attribute(handle, "name")?.unwrap_or_default();
        let owner = self.form_owner(handle)?;
        let mut peers = Vec::new();
        let mut stack = vec![self.tree_root(handle)?];
        while let Some(node) = stack.pop() {
            if self
                .controls
                .get(&node.index)
                .is_some_and(|state| state.role == FormControlRole::Radio)
                && self.attribute(node, "name")?.unwrap_or_default() == name
                && self.form_owner(node)? == owner
                && self.is_focusable(node)
            {
                peers.push(node);
            }
            stack.extend(self.children(node)?.into_iter().rev());
        }
        let Some(index) = peers.iter().position(|node| *node == handle) else {
            return Ok(None);
        };
        if peers.len() < 2 {
            return Ok(None);
        }
        Ok(Some(
            peers[if forward {
                (index + 1) % peers.len()
            } else {
                (index + peers.len() - 1) % peers.len()
            }],
        ))
    }

    pub fn adjust_control(
        &mut self,
        handle: NodeHandle,
        adjustment: ControlAdjustment,
    ) -> Result<ActivationResult, EngineError> {
        self.resolve(handle)?;
        let state = self
            .controls
            .get(&handle.index)
            .cloned()
            .ok_or(EngineError::NotAControl)?;
        if self.is_disabled(handle) {
            return Ok(ActivationResult { changed: vec![] });
        }
        match state.role {
            FormControlRole::Range => {
                let current = finite_number(&state.value).unwrap_or(state.min);
                let delta = match adjustment {
                    ControlAdjustment::Previous => -state.step,
                    ControlAdjustment::Next => state.step,
                    ControlAdjustment::PageBackward => -state.step * 10.0,
                    ControlAdjustment::PageForward => state.step * 10.0,
                    ControlAdjustment::Minimum => state.min - current,
                    ControlAdjustment::Maximum => state.max - current,
                };
                let next =
                    (current + delta).clamp(state.min.min(state.max), state.max.max(state.min));
                if next == current {
                    return Ok(ActivationResult { changed: vec![] });
                }
                self.set_control_value(handle, format_control_number(next))?;
                Ok(ActivationResult {
                    changed: vec![handle],
                })
            }
            FormControlRole::Radio => {
                let name = self
                    .attribute(handle, "name")?
                    .unwrap_or_default()
                    .to_owned();
                if name.is_empty() {
                    return Ok(ActivationResult { changed: vec![] });
                }
                let radios: Vec<_> = self
                    .radio_group_members(handle)?
                    .into_iter()
                    .filter(|node| !self.is_disabled(*node))
                    .collect();
                let Some(index) = radios.iter().position(|node| *node == handle) else {
                    return Ok(ActivationResult { changed: vec![] });
                };
                let target = match adjustment {
                    ControlAdjustment::Previous | ControlAdjustment::PageBackward => {
                        radios[(index + radios.len() - 1) % radios.len()]
                    }
                    ControlAdjustment::Next | ControlAdjustment::PageForward => {
                        radios[(index + 1) % radios.len()]
                    }
                    ControlAdjustment::Minimum => radios[0],
                    ControlAdjustment::Maximum => radios[radios.len() - 1],
                };
                self.activate(target)
            }
            FormControlRole::Select => {
                let mut options = Vec::new();
                self.collect_options(handle, &mut options)?;
                options.retain(|option| !self.is_disabled(*option));
                if options.is_empty() {
                    return Ok(ActivationResult { changed: vec![] });
                }
                let current = options
                    .iter()
                    .position(|option| self.controls[&option.index].selected)
                    .unwrap_or(0);
                let target = match adjustment {
                    ControlAdjustment::Previous | ControlAdjustment::PageBackward => {
                        current.saturating_sub(1)
                    }
                    ControlAdjustment::Next | ControlAdjustment::PageForward => {
                        (current + 1).min(options.len() - 1)
                    }
                    ControlAdjustment::Minimum => 0,
                    ControlAdjustment::Maximum => options.len() - 1,
                };
                let selected = options[target];
                let mut changed = Vec::new();
                for option in options {
                    let is_selected = option == selected;
                    if self.controls[&option.index].selected != is_selected {
                        if let Some(control) = self.controls.get_mut(&option.index) {
                            control.selected = is_selected;
                        }
                        self.sync_bool_attribute(option, "selected", is_selected);
                        changed.push(option);
                    }
                }
                let value = self
                    .attribute(selected, "value")?
                    .unwrap_or_default()
                    .to_owned();
                self.set_control_value(handle, value)?;
                changed.push(handle);
                Ok(ActivationResult { changed })
            }
            _ => Ok(ActivationResult { changed: vec![] }),
        }
    }

    /// Set a range control from a normalized track position. The value is
    /// clamped and snapped to the control's typed min/max/step state.
    pub fn set_range_fraction(
        &mut self,
        handle: NodeHandle,
        fraction: f32,
    ) -> Result<bool, EngineError> {
        self.resolve(handle)?;
        if !fraction.is_finite() {
            return Err(EngineError::InvalidInput("range fraction must be finite"));
        }
        let state = self
            .controls
            .get(&handle.index)
            .cloned()
            .ok_or(EngineError::NotAControl)?;
        if state.role != FormControlRole::Range || self.is_disabled(handle) {
            return Ok(false);
        }
        let low = state.min.min(state.max);
        let high = state.min.max(state.max);
        let raw = state.min + (state.max - state.min) * fraction.clamp(0.0, 1.0) as f64;
        let snapped = if state.step > 0.0 && state.step.is_finite() {
            (state.min + ((raw - state.min) / state.step).round() * state.step).clamp(low, high)
        } else {
            raw.clamp(low, high)
        };
        let current = finite_number(&state.value).unwrap_or(state.min);
        if (snapped - current).abs() <= f64::EPSILON {
            return Ok(false);
        }
        self.set_control_value(handle, format_control_number(snapped))?;
        Ok(true)
    }

    /// Assign live input state independently of activation eligibility.
    /// Authored attributes remain defaults and no input/change events fire.
    pub fn set_checked(&mut self, handle: NodeHandle, checked: bool) -> Result<(), EngineError> {
        let node = self.resolve(handle)?;
        if self.document.node(node).tag != ElementTag::Input {
            return Err(EngineError::NotAControl);
        }
        self.change_checked_state(handle, checked, true)?;
        Ok(())
    }

    pub fn set_indeterminate(
        &mut self,
        handle: NodeHandle,
        indeterminate: bool,
    ) -> Result<(), EngineError> {
        let node = self.resolve(handle)?;
        if self.document.node(node).tag != ElementTag::Input {
            return Err(EngineError::NotAControl);
        }
        let control = self
            .controls
            .get_mut(&handle.index)
            .ok_or(EngineError::NotAControl)?;
        if control.indeterminate != indeterminate {
            control.indeterminate = indeterminate;
            self.document.node_mut(node).form_control_indeterminate = Some(indeterminate);
            self.note_selector_state_change();
            self.mark_dirty(div_style::InvalidationClass::Paint);
        }
        Ok(())
    }

    /// `:hover` covers the elements under a pointer and, for each label among
    /// them, the label's control.
    pub fn is_hovered(&self, handle: NodeHandle) -> Result<bool, EngineError> {
        self.resolve(handle)?;
        for path in self.hover_paths.values() {
            if path.contains(&handle) || self.is_labeled_by_any(handle, path)? {
                return Ok(true);
            }
        }
        Ok(false)
    }

    /// `:active` covers the pressed element and its inclusive ancestors, as
    /// Blink's `Document::UpdateActiveState` sets it on press. The chain is
    /// the pressed element's, so moving the pointer while pressed does not
    /// change it. When the pressed element is removed, the chain starts at
    /// the removed subtree's former parent. A label in the chain makes its
    /// control active too, even a disabled one.
    pub fn is_active(&self, handle: NodeHandle) -> Result<bool, EngineError> {
        self.resolve(handle)?;
        if self.window_focus.key_pressed == Some(handle) {
            return Ok(true);
        }
        if self.window_focus.released == Some(handle) {
            return Ok(false);
        }
        for active in self.active_chains.values() {
            let path = self.path_to_root(*active)?;
            if path.contains(&handle) || self.is_labeled_by_any(handle, &path)? {
                return Ok(true);
            }
        }
        Ok(false)
    }

    pub(crate) fn initialize_control(&mut self, handle: NodeHandle, tag: ElementTag) {
        if let Some(state) = ControlState::for_tag(tag) {
            let node = self.slots[handle.index as usize]
                .node
                .expect("new handle has native node");
            let data = self.document.node_mut(node);
            data.form_control = Some(state.role);
            if state.role == FormControlRole::TextArea {
                data.textarea_value = Some(String::new());
            }
            self.controls.insert(handle.index, state);
        }
    }

    pub(crate) fn sync_control_attribute(&mut self, handle: NodeHandle, name: &str, value: &str) {
        let is_input = self.element_tag(handle) == Ok(ElementTag::Input);
        let browser_defaults = self.browser_defaults();
        let default_value = self
            .sanitized_value(handle, value.to_owned())
            .unwrap_or_default();
        let Some(control) = self.controls.get_mut(&handle.index) else {
            return;
        };
        match name {
            "disabled" => control.disabled = true,
            "checked" => {}
            "selected" => control.selected = true,
            "open" => control.open = true,

            "value" if control.role != FormControlRole::TextArea => {
                control.clear_composition();
                control.set_default_text(default_value);
            }
            "placeholder" => control.placeholder = value.to_owned(),
            "min" => control.min = finite_number(value).unwrap_or(control.min),
            "max" => control.max = finite_number(value).unwrap_or(control.max),
            "step" => {
                control.step = finite_number(value)
                    .filter(|value| *value > 0.0)
                    .unwrap_or(1.0)
            }
            "type" if is_input => {
                control.select((0, 0, SelectionDirection::Forward));
                control.role = match value.to_ascii_lowercase().as_str() {
                    "checkbox" => FormControlRole::Checkbox,
                    "radio" => FormControlRole::Radio,
                    "range" => FormControlRole::Range,
                    "color" => FormControlRole::ColorInput,
                    "date" => FormControlRole::DateInput,
                    "time" | "month" | "week" | "datetime-local" if browser_defaults => {
                        FormControlRole::DateInput
                    }
                    "file" => FormControlRole::FileInput,
                    "button" | "submit" | "reset" => FormControlRole::Button,
                    _ => FormControlRole::TextInput,
                };
                if !matches!(
                    control.role,
                    FormControlRole::TextInput | FormControlRole::TextArea
                ) {
                    control.intrinsic_capture_scrollbar_width = None;
                }
                if control.role == FormControlRole::Range && control.value.is_empty() {
                    control.value = control.middle_value();
                }
                control.password = value.eq_ignore_ascii_case("password");
                if let Some(node) = self.slots[handle.index as usize].node {
                    self.document.node_mut(node).form_control = Some(control.role);
                }
            }
            _ => {}
        }
        if let Some(node) = self.slots[handle.index as usize].node {
            self.document.node_mut(node).form_control_disabled = control.disabled;
        }
        let clean_checked = name == "checked" && !control.checked_dirty;
        self.sync_live_checkable_paint_state(handle);
        if clean_checked {
            self.change_checked_state(handle, true, false)
                .expect("validated control handle");
        }
        if matches!(name, "type" | "name" | "form") {
            self.reset_radio_association(handle)
                .expect("validated control handle");
        }
    }

    pub(crate) fn remove_control_attribute(&mut self, handle: NodeHandle, name: &str) {
        let is_input = self.element_tag(handle) == Ok(ElementTag::Input);
        let default_text = (name == "value")
            .then(|| self.default_text(handle).ok().flatten())
            .flatten()
            .and_then(|text| self.sanitized_value(handle, text).ok());
        let Some(control) = self.controls.get_mut(&handle.index) else {
            return;
        };
        match name {
            // The value is not dirty here. A select's value is its chosen
            // option's, whatever attribute it carries.
            "value"
                if !matches!(
                    control.role,
                    FormControlRole::Select | FormControlRole::TextArea
                ) =>
            {
                control.clear_composition();
                let text = match default_text {
                    None if control.role == FormControlRole::Range => control.middle_value(),
                    text => text.unwrap_or_default(),
                };
                control.set_default_text(text);
            }
            "disabled" => control.disabled = false,
            "checked" => {}
            "selected" => control.selected = false,
            "open" => control.open = false,

            "placeholder" => control.placeholder.clear(),
            "type" if is_input => {
                control.role = FormControlRole::TextInput;
                control.password = false;
            }
            _ => {}
        }
        if let Some(node) = self.slots[handle.index as usize].node {
            self.document.node_mut(node).form_control = Some(control.role);
            self.document.node_mut(node).form_control_disabled = control.disabled;
        }
        let clean_checked = name == "checked" && !control.checked_dirty;
        self.sync_live_checkable_paint_state(handle);
        if clean_checked {
            self.change_checked_state(handle, false, false)
                .expect("validated control handle");
        }
        if matches!(name, "type" | "name" | "form") {
            self.reset_radio_association(handle)
                .expect("validated control handle");
        }
    }

    pub(crate) fn path_to_root(&self, target: NodeHandle) -> Result<Vec<NodeHandle>, EngineError> {
        let target = self.public_event_target(target);
        let mut result = vec![target];
        let mut current = target;
        while let Some(parent) = self.parent(current)? {
            result.push(parent);
            current = parent;
        }
        Ok(result)
    }

    /// Query the control's own disabled state, without group inheritance.
    pub fn is_own_disabled(&self, handle: NodeHandle) -> Result<bool, EngineError> {
        let node = self.resolve(handle)?;
        Ok(self.document.own_form_control_disabled(node))
    }

    /// Select native control decoration or authored decoration through the
    /// retained paint pipeline. This changes no role, callbacks or default.
    pub fn set_native_control_appearance(
        &mut self,
        handle: NodeHandle,
        enabled: bool,
    ) -> Result<(), EngineError> {
        let node = self.resolve(handle)?;
        if !self.controls.contains_key(&handle.index) {
            return Err(EngineError::NotAControl);
        }
        if self.document.node(node).form_control_native_appearance != enabled {
            self.document.node_mut(node).form_control_native_appearance = enabled;
            self.mark_dirty(div_style::InvalidationClass::Intrinsic);
        }
        Ok(())
    }

    /// Query own or inherited disabled state without layout or mutation.
    /// Invalid and foreign handles fail before the retained tree is accessed.
    pub fn is_effectively_disabled(&self, handle: NodeHandle) -> Result<bool, EngineError> {
        let node = self.resolve(handle)?;
        Ok(self.document.effective_form_control_disabled(node))
    }

    fn is_disabled(&self, handle: NodeHandle) -> bool {
        self.is_effectively_disabled(handle).unwrap_or(false)
    }

    pub(crate) fn is_focusable(&self, handle: NodeHandle) -> bool {
        let Ok(node) = self.resolve(handle) else {
            return false;
        };
        if !self.node_is_connected(node)
            || self.is_disabled(handle)
            || self.document.node(node).style.visibility != div_style::Visibility::Visible
            || !self.is_inside_modal(handle)
            || self.is_unboxed_svg_content(node)
        {
            return false;
        }
        // A hidden ancestor suppresses the native focus target even when its
        // descendants have retained control state. This reads style only and
        // does not force layout before synchronous focus callbacks.
        let mut ancestor = node;
        while !ancestor.is_none() {
            let data = self.document.node(ancestor);
            if data.style.display == div_style::Display::None {
                return false;
            }
            ancestor = data.parent;
        }
        // A scroller is focusable by script and keyboard; it reads the
        // latest layout (`focus_navigation.rs`).
        self.has_focus_semantics(handle) || self.is_focusable_scroller(handle)
    }

    /// Outside the inert part of the document (`dialog.rs`).
    fn is_inside_modal(&self, handle: NodeHandle) -> bool {
        !self.is_inert(handle)
    }

    fn focus_candidates(&self) -> Result<Vec<NodeHandle>, EngineError> {
        let root = self.inert_scope().unwrap_or_else(|| self.root());
        let mut candidates = Vec::new();
        let mut order = 0usize;
        self.collect_focus_candidates(root, &mut order, &mut candidates)?;
        candidates.sort_by(|left, right| match (left.0, right.0) {
            (Some(a), Some(b)) if a > 0 && b > 0 => a.cmp(&b).then(left.1.cmp(&right.1)),
            (Some(a), _) if a > 0 => Ordering::Less,
            (_, Some(b)) if b > 0 => Ordering::Greater,
            _ => left.1.cmp(&right.1),
        });
        Ok(candidates.into_iter().map(|(_, _, node)| node).collect())
    }

    fn collect_focus_candidates(
        &self,
        node: NodeHandle,
        order: &mut usize,
        result: &mut Vec<(Option<i32>, usize, NodeHandle)>,
    ) -> Result<(), EngineError> {
        if self.is_keyboard_focusable(node) {
            result.push((self.tabindex(node), *order, node));
        }
        *order += 1;
        for child in self.presentation_children(node)? {
            self.collect_focus_candidates(child, order, result)?;
        }
        Ok(())
    }

    fn collect_focus_document_order(
        &self,
        node: NodeHandle,
        result: &mut Vec<NodeHandle>,
    ) -> Result<(), EngineError> {
        result.push(node);
        for child in self.presentation_children(node)? {
            self.collect_focus_document_order(child, result)?;
        }
        Ok(())
    }

    fn sync_live_checkable_paint_state(&mut self, handle: NodeHandle) {
        // Every checked and indeterminate change paints through here.
        self.note_selector_state_change();
        if let (Some(control), Some(node)) = (
            self.controls.get(&handle.index),
            self.slots[handle.index as usize].node,
        ) {
            let data = self.document.node_mut(node);
            data.form_control_checked = Some(control.checked);
            data.form_control_indeterminate = Some(control.indeterminate);
        }
    }

    pub(crate) fn set_checked_internal(&mut self, handle: NodeHandle, checked: bool) {
        let control = self
            .controls
            .get_mut(&handle.index)
            .expect("validated input control");
        control.checked = checked;
        control.checked_dirty = true;
        self.sync_live_checkable_paint_state(handle);
    }

    fn change_checked_state(
        &mut self,
        handle: NodeHandle,
        checked: bool,
        dirty: bool,
    ) -> Result<Vec<NodeHandle>, EngineError> {
        self.resolve(handle)?;
        let control = self
            .controls
            .get_mut(&handle.index)
            .ok_or(EngineError::NotAControl)?;
        if dirty {
            control.checked_dirty = true;
        }
        if control.checked == checked {
            return Ok(Vec::new());
        }
        let radio = control.role == FormControlRole::Radio;
        let mut changed = Vec::new();
        if radio && checked {
            for peer in self.radio_peers_to_uncheck(handle)? {
                if peer != handle && self.controls[&peer.index].checked {
                    self.set_checked_internal(peer, false);
                    changed.push(peer);
                }
            }
        }
        let control = self
            .controls
            .get_mut(&handle.index)
            .expect("validated control");
        control.checked = checked;
        self.sync_live_checkable_paint_state(handle);
        changed.push(handle);
        self.mark_dirty(div_style::InvalidationClass::Paint);
        Ok(changed)
    }

    pub(crate) fn tree_root(&self, handle: NodeHandle) -> Result<NodeHandle, EngineError> {
        self.resolve(handle)?;
        let mut root = handle;
        while let Some(parent) = self.parent(root)? {
            root = parent;
        }
        Ok(root)
    }

    pub(crate) fn radio_group_members(
        &self,
        handle: NodeHandle,
    ) -> Result<Vec<NodeHandle>, EngineError> {
        self.resolve(handle)?;
        let name = self.attribute(handle, "name")?.unwrap_or_default();
        if name.is_empty() {
            return Ok(vec![handle]);
        }
        let owner = self.form_owner(handle)?;
        let mut members = Vec::new();
        let mut stack = vec![self.tree_root(handle)?];
        while let Some(node) = stack.pop() {
            if self
                .controls
                .get(&node.index)
                .is_some_and(|control| control.role == FormControlRole::Radio)
                && self.attribute(node, "name")? == Some(name)
                && self.form_owner(node)? == owner
            {
                members.push(node);
            }
            stack.extend(self.children(node)?.into_iter().rev());
        }
        Ok(members)
    }

    fn collect_options(
        &self,
        node: NodeHandle,
        result: &mut Vec<NodeHandle>,
    ) -> Result<(), EngineError> {
        for child in self.children(node)? {
            if self
                .controls
                .get(&child.index)
                .is_some_and(|control| control.role == FormControlRole::Option)
            {
                result.push(child);
            }
            self.collect_options(child, result)?;
        }
        Ok(())
    }

    pub(crate) fn sync_bool_attribute(&mut self, handle: NodeHandle, name: &str, value: bool) {
        if let Ok(node) = self.resolve(handle) {
            self.write_engine_attribute(node, name, value.then_some(""));
        }
    }

    pub(crate) fn sync_selection_attributes(&mut self, handle: NodeHandle) {
        // Edits change `:placeholder-shown`; every edit path syncs here.
        self.note_selector_state_change();
        let Some(control) = self.controls.get(&handle.index) else {
            return;
        };
        let (anchor, focus, composition) = (
            control.selection_anchor,
            control.selection_focus,
            control.composition,
        );
        let Ok(node) = self.resolve(handle) else {
            return;
        };
        self.write_engine_attribute(
            node,
            "data-divui-selection-anchor",
            Some(&anchor.to_string()),
        );
        self.write_engine_attribute(node, "data-divui-selection-focus", Some(&focus.to_string()));
        let (start, end) = match composition {
            Some((start, end)) => (Some(start.to_string()), Some(end.to_string())),
            None => (None, None),
        };
        self.write_engine_attribute(node, "data-divui-composition-start", start.as_deref());
        self.write_engine_attribute(node, "data-divui-composition-end", end.as_deref());
        self.show_caret(handle);
    }
}

fn is_editable_role(role: FormControlRole) -> bool {
    matches!(role, FormControlRole::TextInput | FormControlRole::TextArea)
}

fn finite_number(value: &str) -> Option<f64> {
    value.parse::<f64>().ok().filter(|value| value.is_finite())
}

fn format_control_number(value: f64) -> String {
    if value.fract() == 0.0 {
        format!("{value:.0}")
    } else {
        value.to_string()
    }
}

fn ordered(a: usize, b: usize) -> (usize, usize) {
    if a <= b {
        (a, b)
    } else {
        (b, a)
    }
}

fn previous_boundary(value: &str, offset: usize) -> usize {
    let offset = offset.min(value.len());
    value
        .grapheme_indices(true)
        .map(|(index, _)| index)
        .chain(std::iter::once(value.len()))
        .take_while(|index| *index <= offset)
        .last()
        .unwrap_or(0)
}

fn move_boundary(
    value: &str,
    offset: usize,
    direction: TextDirection,
    unit: TextUnit,
    hidden: bool,
) -> usize {
    let forward = direction == TextDirection::Forward;
    match unit {
        TextUnit::Document if forward => value.len(),
        TextUnit::Document => 0,
        TextUnit::Line if forward => value[offset..]
            .find('\n')
            .map_or(value.len(), |index| offset + index),
        TextUnit::Line => value[..offset].rfind('\n').map_or(0, |index| index + 1),
        TextUnit::Grapheme if forward => text_entry::next_grapheme(value, offset),
        TextUnit::Grapheme => text_entry::previous_grapheme(value, offset),
        TextUnit::Word => text_entry::word_move(value, offset, forward, hidden),
    }
}

fn common_root_suffix(a: &[NodeHandle], b: &[NodeHandle]) -> usize {
    a.iter()
        .rev()
        .zip(b.iter().rev())
        .take_while(|(a, b)| a == b)
        .count()
}

#[cfg(test)]
mod tests {
    use super::*;
    use div_style::{Display, LengthValue, StyleProperty};

    fn sized_control(engine: &mut Engine, tag: ElementTag) -> NodeHandle {
        let node = engine.create_element(tag).unwrap();
        engine.append_child(engine.root(), node).unwrap();
        engine
            .set_property(node, StyleProperty::Display, Display::Block.into())
            .unwrap();
        engine
            .set_property(node, StyleProperty::Width, LengthValue::px(40.0).into())
            .unwrap();
        engine
            .set_property(node, StyleProperty::Height, LengthValue::px(40.0).into())
            .unwrap();
        node
    }

    #[test]
    fn event_route_is_capture_target_bubble() {
        let mut engine =
            Engine::new(crate::ViewportMetrics::from_logical_size(100.0, 100.0, 1.0).unwrap())
                .unwrap();
        let parent = engine.create_element(ElementTag::Div).unwrap();
        engine.append_child(engine.root(), parent).unwrap();
        let child = engine.create_element(ElementTag::Button).unwrap();
        engine.append_child(parent, child).unwrap();
        let route = engine.event_route(child).unwrap();
        assert_eq!(route.target, child);
        assert_eq!(route.steps.first().unwrap().phase, EventPhase::Capture);
        assert_eq!(
            route
                .steps
                .iter()
                .filter(|step| step.phase == EventPhase::Target)
                .count(),
            1
        );
        assert_eq!(route.steps.last().unwrap().phase, EventPhase::Bubble);
    }

    #[test]
    fn pointer_state_synthesizes_enter_leave_and_activation() {
        let mut engine =
            Engine::new(crate::ViewportMetrics::from_logical_size(100.0, 100.0, 1.0).unwrap())
                .unwrap();
        let button = sized_control(&mut engine, ElementTag::Button);
        let moved = engine
            .pointer_event(7, PointerEventKind::Move, 10.0, 10.0)
            .unwrap();
        assert_eq!(moved.target, Some(button));
        assert!(moved.entered.contains(&button));
        engine
            .pointer_event(7, PointerEventKind::Down, 10.0, 10.0)
            .unwrap();
        assert_eq!(
            engine
                .pointer_event(7, PointerEventKind::Up, 10.0, 10.0)
                .unwrap()
                .activation,
            Some(button)
        );
    }

    /// Removing the `:active` element hands the chain to the removed
    /// subtree's former parent, inserting it again does not take the chain
    /// back, and the release activates nothing (pinned Chromium 147,
    /// `tests/fidelity/fixtures/active-chain-removal-v1`).
    #[test]
    fn a_removed_active_element_hands_the_chain_to_its_former_parent() {
        let mut engine =
            Engine::new(crate::ViewportMetrics::from_logical_size(100.0, 100.0, 1.0).unwrap())
                .unwrap();
        let parent = sized_control(&mut engine, ElementTag::Div);
        let child = engine.create_element(ElementTag::Div).unwrap();
        engine.append_child(parent, child).unwrap();
        engine
            .set_property(child, StyleProperty::Display, Display::Block.into())
            .unwrap();
        for property in [StyleProperty::Width, StyleProperty::Height] {
            engine
                .set_property(child, property, LengthValue::px(20.0).into())
                .unwrap();
        }
        engine
            .pointer_event(1, PointerEventKind::Down, 10.0, 10.0)
            .unwrap();
        assert!(engine.is_active(child).unwrap());

        engine.detach(child).unwrap();
        assert!(!engine.is_active(child).unwrap());
        assert!(engine.is_active(parent).unwrap());
        assert!(engine.is_active(engine.root()).unwrap());
        engine.append_child(engine.root(), child).unwrap();
        assert!(!engine.is_active(child).unwrap());
        assert!(engine.is_active(parent).unwrap());

        let release = engine
            .pointer_event(1, PointerEventKind::Up, 10.0, 10.0)
            .unwrap();
        assert_eq!(release.pressed, None);
        assert_eq!(release.activation, None);
        assert!(!engine.is_active(parent).unwrap());

        // Destroying an ancestor of the pressed element moves the chain to
        // that ancestor's parent.
        engine.append_or_move_child(parent, child).unwrap();
        engine
            .pointer_event(1, PointerEventKind::Down, 10.0, 10.0)
            .unwrap();
        assert!(engine.is_active(child).unwrap());
        engine.remove(parent).unwrap();
        assert!(engine.is_active(engine.root()).unwrap());
        engine
            .pointer_event(1, PointerEventKind::Up, 10.0, 10.0)
            .unwrap();
        assert!(!engine.is_active(engine.root()).unwrap());
    }

    #[test]
    fn leaving_the_window_leaves_the_whole_hover_path_and_keeps_the_press() {
        let mut engine =
            Engine::new(crate::ViewportMetrics::from_logical_size(100.0, 100.0, 1.0).unwrap())
                .unwrap();
        let button = sized_control(&mut engine, ElementTag::Button);
        let entered = engine
            .pointer_event(1, PointerEventKind::Move, 10.0, 10.0)
            .unwrap()
            .entered;
        engine
            .pointer_event(1, PointerEventKind::Down, 10.0, 10.0)
            .unwrap();
        let mut expected = entered.clone();
        expected.reverse();
        assert_eq!(expected.first(), Some(&button));

        // Destructured: the renderer contract counts a field access named like a
        // style field as a reader of that style field.
        let PointerUpdate {
            target,
            left,
            entered: entered_on_leave,
            ..
        } = engine.pointer_leave(1);
        assert_eq!(left, expected);
        assert_eq!(target, None);
        assert!(entered_on_leave.is_empty());
        assert!(!engine.is_hovered(button).unwrap());
        assert!(engine.is_active(button).unwrap());
        // A second leave has nothing left to leave.
        let PointerUpdate { left, .. } = engine.pointer_leave(1);
        assert!(left.is_empty());

        // Coming back in enters the path again and the press still clicks.
        let back = engine
            .pointer_event(1, PointerEventKind::Move, 10.0, 10.0)
            .unwrap();
        assert_eq!(back.entered, entered);
        assert_eq!(
            engine
                .pointer_event(1, PointerEventKind::Up, 10.0, 10.0)
                .unwrap()
                .activation,
            Some(button)
        );
    }

    #[test]
    fn text_editing_uses_grapheme_boundaries_and_supports_undo() {
        let mut engine =
            Engine::new(crate::ViewportMetrics::from_logical_size(100.0, 100.0, 1.0).unwrap())
                .unwrap();
        let input = sized_control(&mut engine, ElementTag::Input);
        engine.set_control_value(input, "á👩‍💻z").unwrap();
        engine
            .edit_text(
                input,
                EditCommand::Delete {
                    direction: TextDirection::Backward,
                    unit: TextUnit::Grapheme,
                },
            )
            .unwrap();
        assert_eq!(engine.control_state(input).unwrap().unwrap().value, "á👩‍💻");
        engine.edit_text(input, EditCommand::Undo).unwrap();
        assert_eq!(engine.control_state(input).unwrap().unwrap().value, "á👩‍💻z");
    }

    #[test]
    fn checkbox_and_named_radio_activation_are_deterministic() {
        let mut engine =
            Engine::new(crate::ViewportMetrics::from_logical_size(100.0, 100.0, 1.0).unwrap())
                .unwrap();
        let checkbox = sized_control(&mut engine, ElementTag::Input);
        engine.set_attribute(checkbox, "type", "checkbox").unwrap();
        engine.activate(checkbox).unwrap();
        assert!(engine.control_state(checkbox).unwrap().unwrap().checked);

        let a = sized_control(&mut engine, ElementTag::Input);
        let b = sized_control(&mut engine, ElementTag::Input);
        for radio in [a, b] {
            engine.set_attribute(radio, "type", "radio").unwrap();
            engine.set_attribute(radio, "name", "group").unwrap();
        }
        engine.activate(a).unwrap();
        engine.activate(b).unwrap();
        assert!(!engine.control_state(a).unwrap().unwrap().checked);
        assert!(engine.control_state(b).unwrap().unwrap().checked);
    }

    #[test]
    fn input_button_type_attributes_preserve_button_role() {
        let mut engine =
            Engine::new(crate::ViewportMetrics::from_logical_size(100.0, 100.0, 1.0).unwrap())
                .unwrap();
        for input_type in ["button", "submit", "reset"] {
            let input = sized_control(&mut engine, ElementTag::Input);
            engine.set_attribute(input, "type", input_type).unwrap();
            assert_eq!(
                engine.control_state(input).unwrap().unwrap().role,
                FormControlRole::Button
            );
        }
    }
}

pub(crate) fn scalar_boundary(value: &str, offset: usize) -> usize {
    let mut offset = offset.min(value.len());
    while !value.is_char_boundary(offset) {
        offset -= 1;
    }
    offset
}

impl Engine {
    /// Replace an input/textarea range without input/change events.
    /// Document supplies deferred selection notifications after releasing borrows.
    /// Offsets are UTF-8 bytes. Reversed ranges and code-point splits are errors.
    pub fn replace_control_range(
        &mut self,
        handle: NodeHandle,
        replacement: &str,
        start: usize,
        end: usize,
        mode: RangeSelectionMode,
    ) -> Result<(), EngineError> {
        self.resolve(handle)?;
        if start > end {
            return Err(EngineError::InvalidSelection);
        }
        let (value, anchor, focus) = {
            let control = self
                .controls
                .get(&handle.index)
                .ok_or(EngineError::NotEditable)?;
            if !is_editable_role(control.role) {
                return Err(EngineError::NotEditable);
            }
            let start = start.min(control.value.len());
            let end = end.min(control.value.len());
            if !control.value.is_char_boundary(start) || !control.value.is_char_boundary(end) {
                return Err(EngineError::InvalidSelection);
            }
            let (old_start, old_end) = control.selection();
            let inserted_end = start
                .checked_add(replacement.len())
                .ok_or(EngineError::InvalidSelection)?;
            // The checked final length bounds every adjusted selection.
            control
                .value
                .len()
                .checked_sub(end - start)
                .and_then(|length| length.checked_add(replacement.len()))
                .ok_or(EngineError::InvalidSelection)?;
            let shifted = |offset: usize| offset - (end - start) + replacement.len();
            let (new_start, new_end) = match mode {
                RangeSelectionMode::Select => (start, inserted_end),
                RangeSelectionMode::Start => (start, start),
                RangeSelectionMode::End => (inserted_end, inserted_end),
                RangeSelectionMode::Preserve => (
                    if old_start > end {
                        shifted(old_start)
                    } else if old_start > start {
                        start
                    } else {
                        old_start
                    },
                    if old_end > end {
                        shifted(old_end)
                    } else if old_end > start {
                        inserted_end
                    } else {
                        old_end
                    },
                ),
            };
            let mut value = control.value.clone();
            value.replace_range(start..end, replacement);
            // Match programmatic value sanitization for the retained control.
            // Selection calculations above use authored replacement bytes;
            // clamp after sanitization, preserving the existing native units.
            let value: String = if control.role == FormControlRole::TextArea {
                value.replace("\r\n", "\n").replace('\r', "\n")
            } else {
                value
                    .chars()
                    .filter(|character| !matches!(character, '\r' | '\n'))
                    .collect()
            };
            // setRangeText resets selection direction; native anchor/focus follows
            // ordered positions. Verify this choice against Unicode references.
            let new_start = scalar_boundary(&value, new_start.min(value.len()));
            let new_end = scalar_boundary(&value, new_end.min(value.len()));
            (value, new_start, new_end)
        };
        self.set_control_value(handle, value)?;
        self.set_selection_range(handle, anchor, focus, SelectionDirection::None)
    }
}
