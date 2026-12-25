//! Undo and redo.
//!
//! What one undo takes back follows Chrome's text fields, as recorded in
//! `tests/fidelity/fixtures/editor-v1/undo-linux.json`: typing goes on in one
//! step until the caret moves or a character is deleted backward, deletions
//! in a row are one step, and a paste, a cut or a deleted word are steps of
//! their own.

use crate::buffer::{Buffer, Position};
use std::collections::VecDeque;

/// The two ends of the selection. The caret is at `head`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Selection {
    pub anchor: Position,
    pub head: Position,
}

impl Selection {
    pub fn caret(at: Position) -> Self {
        Self {
            anchor: at,
            head: at,
        }
    }

    pub fn is_empty(&self) -> bool {
        self.anchor == self.head
    }

    pub fn from(&self) -> Position {
        self.anchor.min(self.head)
    }

    pub fn to(&self) -> Position {
        self.anchor.max(self.head)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EditKind {
    Type,
    /// Committed input method text: joins typing, and nothing joins it.
    Compose,
    DeleteBackward,
    DeleteForward,
    DeleteWord,
    /// A step of its own.
    Single,
}

/// `removed` was at `at`, and `inserted` took its place.
#[derive(Debug)]
struct Step {
    at: Position,
    removed: String,
    inserted: String,
    before: Selection,
    after: Selection,
    /// Names the text this step leads to.
    revision: u64,
}

impl Step {
    fn bytes(&self) -> usize {
        self.removed.len() + self.inserted.len() + size_of::<Self>()
    }
}

/// The oldest steps go when the history holds more bytes than this.
const MAX_BYTES: usize = 64 << 20;

#[derive(Debug, Default)]
pub struct History {
    done: VecDeque<Step>,
    undone: Vec<Step>,
    /// The kind of the last edit, while another can still join its step.
    open: Option<EditKind>,
    bytes: usize,
    /// The revision before the oldest step, and the newest one given out.
    base: u64,
    newest: u64,
}

impl History {
    /// End the step: the next edit starts another.
    pub fn close(&mut self) {
        self.open = None;
    }

    pub fn can_undo(&self) -> bool {
        !self.done.is_empty()
    }

    pub fn can_redo(&self) -> bool {
        !self.undone.is_empty()
    }

    /// Names the present text: undoing back to it gives the same number.
    pub fn revision(&self) -> u64 {
        self.done.back().map_or(self.base, |step| step.revision)
    }

    /// Edit `buffer`, record it, and return the caret after it.
    pub fn edit(
        &mut self,
        buffer: &mut Buffer,
        (from, to): (Position, Position),
        inserted: &str,
        kind: EditKind,
        before: Selection,
    ) -> Position {
        for step in self.undone.drain(..) {
            self.bytes -= step.bytes();
        }
        let joins = match (self.open, kind) {
            (None, _) | (_, EditKind::Single | EditKind::DeleteWord) => false,
            (Some(open), EditKind::DeleteBackward) => {
                matches!(open, EditKind::DeleteBackward | EditKind::DeleteWord)
            }
            _ => true,
        };
        self.newest += 1;
        let joined = if joins { self.done.pop_back() } else { None };
        let mut step = match joined {
            Some(mut step) => {
                self.bytes -= step.bytes();
                let step_end = step.at.after(&step.inserted);
                if from == step_end && to == from {
                    step.inserted.push_str(inserted);
                } else {
                    let (start, end) = (step.at.min(from), step_end.max(to));
                    step.removed = buffer.slice(start, step.at)
                        + &step.removed
                        + &buffer.slice(step_end, end);
                    step.inserted = buffer.slice(start, from) + inserted + &buffer.slice(to, end);
                    step.at = start;
                }
                step
            }
            None => Step {
                at: from,
                removed: buffer.slice(from, to),
                inserted: inserted.to_owned(),
                before,
                after: before,
                revision: 0,
            },
        };
        let caret = buffer.replace(from, to, inserted);
        step.after = Selection::caret(caret);
        step.revision = self.newest;
        self.bytes += step.bytes();
        self.done.push_back(step);
        while self.bytes > MAX_BYTES && self.done.len() > 1 {
            if let Some(oldest) = self.done.pop_front() {
                self.bytes -= oldest.bytes();
                self.base = oldest.revision;
            }
        }
        self.open = match kind {
            EditKind::Single | EditKind::Compose => None,
            kind => Some(kind),
        };
        caret
    }

    /// Take the last step back and return the selection before it.
    pub fn undo(&mut self, buffer: &mut Buffer) -> Option<Selection> {
        self.open = None;
        let step = self.done.pop_back()?;
        buffer.replace(step.at, step.at.after(&step.inserted), &step.removed);
        let before = step.before;
        self.undone.push(step);
        Some(before)
    }

    /// Do the last undone step again and return the selection after it.
    pub fn redo(&mut self, buffer: &mut Buffer) -> Option<Selection> {
        self.open = None;
        let step = self.undone.pop()?;
        buffer.replace(step.at, step.at.after(&step.removed), &step.inserted);
        let after = step.after;
        self.done.push_back(step);
        Some(after)
    }
}
