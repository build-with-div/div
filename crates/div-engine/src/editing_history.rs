//! Reversible authored mutations made by editing-host defaults. Programmatic
//! changes take the ordinary engine APIs and never write to this journal.

use super::*;
use crate::PageSelection;
use std::collections::HashSet;

#[path = "composed_paint.rs"]
mod composed_paint;
#[path = "preedit.rs"]
mod preedit;

/// Which host edits can be combined with the preceding transaction.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HostEditKind {
    /// Adjacent committed typing.
    Typing,
    /// Adjacent deletions with the same intent.
    Delete(TextDirection, TextUnit),
    /// An independent transaction, such as a paste or paragraph split.
    Other,
}

#[derive(Default, Debug)]
pub(crate) struct HostHistory {
    pending: Option<Vec<Mutation>>,
    composition: Option<HostComposition>,
    undo: Vec<Transaction>,
    redo: Vec<Transaction>,
    parked: HashSet<NodeHandle>,
    join: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Position {
    parent: NodeHandle,
    next: Option<NodeHandle>,
}

#[derive(Debug)]
enum Mutation {
    Text {
        node: NodeHandle,
        offset: usize,
        before: String,
        after: String,
    },
    Place {
        node: NodeHandle,
        before: Option<Position>,
        after: Option<Position>,
    },
}

#[derive(Debug)]
struct Transaction {
    host: NodeHandle,
    before: PageSelection,
    after: PageSelection,
    kind: HostEditKind,
    mutations: Vec<Mutation>,
}

#[derive(Debug)]
struct HostComposition {
    host: NodeHandle,
    original: PageSelection,
    first_preview: Option<PageSelection>,
    preview: Option<PageSelection>,
    text: String,
    mutations: Vec<Mutation>,
}

impl Engine {
    /// Apply one user edit and return the kind of the transaction it belongs to.
    pub fn record_host_edit(
        &mut self,
        host: NodeHandle,
        kind: HostEditKind,
        apply: impl FnOnce(&mut Self) -> Result<bool, EngineError>,
    ) -> Result<Option<HostEditKind>, EngineError> {
        let before = self.host_history_selection(host)?;
        self.page_selection.host_history.pending = Some(Vec::new());
        let result = apply(self);
        let mutations = self
            .page_selection
            .host_history
            .pending
            .take()
            .unwrap_or_default();
        if let Err(error) = result {
            // An edit is done whole or not at all.
            for mutation in mutations.iter().rev() {
                self.replay_host_mutation(mutation, false)?;
            }
            self.restore_host_history_selection(host, before)?;
            self.collect_host_history_nodes()?;
            return Err(error);
        }
        if mutations.is_empty() {
            // What is typed after a key that found nothing to delete is
            // undone by itself (`table-letters`).
            self.page_selection.host_history.join = false;
            self.collect_host_history_nodes()?;
            return Ok(None);
        }
        let after = self.host_history_selection(host)?;
        let history = &mut self.page_selection.host_history;
        history.redo.retain(|transaction| transaction.host != host);
        let joined = history.undo.last_mut().filter(|last| {
            history.join
                && last.host == host
                && last.after == before
                && before.is_collapsed()
                && match (last.kind, kind) {
                    // What is typed after a deletion is undone with it.
                    (_, HostEditKind::Typing) => last.kind != HostEditKind::Other,
                    (HostEditKind::Delete(..), HostEditKind::Delete(_, TextUnit::Grapheme)) => {
                        last.kind == kind
                            || matches!(last.kind, HostEditKind::Delete(_, TextUnit::Word))
                    }
                    _ => false,
                }
        });
        let effective = if let Some(last) = joined {
            last.mutations.extend(mutations);
            last.after = after;
            match (last.kind, kind) {
                (HostEditKind::Delete(_, TextUnit::Word), HostEditKind::Delete(direction, _)) => {
                    HostEditKind::Delete(direction, TextUnit::Word)
                }
                (_, HostEditKind::Typing) => {
                    last.kind = kind;
                    kind
                }
                _ => kind,
            }
        } else {
            history.undo.push(Transaction {
                host,
                kind,
                before,
                after,
                mutations,
            });
            kind
        };
        history.join = true;
        if history.undo.len() > 100 {
            history.undo.remove(0);
        }
        self.collect_host_history_nodes()?;
        Ok(Some(effective))
    }

    /// Whether the focused host has a transaction in the requested direction.
    pub fn can_traverse_host_history(&self, host: NodeHandle, redo: bool) -> bool {
        let history = &self.page_selection.host_history;
        let stack = if redo { &history.redo } else { &history.undo };
        stack.iter().any(|transaction| transaction.host == host)
    }

    /// Undo or redo an editing-host transaction without recording the replay.
    pub fn traverse_host_history(
        &mut self,
        host: NodeHandle,
        redo: bool,
    ) -> Result<bool, EngineError> {
        let history = &mut self.page_selection.host_history;
        history.join = false;
        let stack = if redo {
            &mut history.redo
        } else {
            &mut history.undo
        };
        let Some(index) = stack
            .iter()
            .rposition(|transaction| transaction.host == host)
        else {
            return Ok(false);
        };
        let transaction = stack.remove(index);
        if redo {
            for mutation in &transaction.mutations {
                self.replay_host_mutation(mutation, true)?;
            }
        } else {
            for mutation in transaction.mutations.iter().rev() {
                self.replay_host_mutation(mutation, false)?;
            }
        }
        let selection = if redo {
            transaction.after
        } else {
            transaction.before
        };
        self.restore_host_history_selection(host, selection)?;
        let history = &mut self.page_selection.host_history;
        if redo {
            history.undo.push(transaction);
        } else {
            history.redo.push(transaction);
        }
        self.reveal_editing_caret()?;
        Ok(true)
    }

    fn host_history_selection(&self, host: NodeHandle) -> Result<PageSelection, EngineError> {
        let root = self.resolve(host)?;
        if let Some(selection) = self.page_selection().filter(|s| {
            self.resolve(s.anchor.node)
                .is_ok_and(|node| self.editing_root(node) == Some(root))
                && self
                    .resolve(s.focus.node)
                    .is_ok_and(|node| self.editing_root(node) == Some(root))
        }) {
            let anchor = self.out_of_break(selection.anchor);
            let focus = self.out_of_break(selection.focus);
            if selection.is_collapsed() {
                let point = self.history_point(anchor, false);
                return Ok(PageSelection {
                    anchor: point,
                    focus: point,
                });
            }
            let flow = self.host_flow(root, host);
            return Ok(if flow.index(anchor) < flow.index(focus) {
                PageSelection {
                    anchor,
                    focus: self.history_point(focus, true),
                }
            } else {
                PageSelection {
                    anchor: self.history_point(anchor, true),
                    focus,
                }
            });
        }
        let point = self.editing_host_caret(host, root);
        Ok(PageSelection {
            anchor: point,
            focus: point,
        })
    }

    fn restore_host_history_selection(
        &mut self,
        host: NodeHandle,
        selection: PageSelection,
    ) -> Result<(), EngineError> {
        let root = self.resolve(host)?;
        let clamp = |point: PagePoint| {
            let node = self.resolve(point.node).ok()?;
            if self.editing_root(node) != Some(root) {
                return None;
            }
            let offset = if self.is_editing_text(point.node) {
                let value = self.text_data(point.node).ok()?;
                let mut offset = point.offset.min(value.len());
                while !value.is_char_boundary(offset) {
                    offset -= 1;
                }
                offset
            } else {
                point.offset.min(self.child_nodes(point.node).ok()?.len())
            };
            Some(PagePoint { offset, ..point })
        };
        let fallback = self.editing_host_caret(host, root);
        self.set_page_selection(
            clamp(selection.anchor).unwrap_or(fallback),
            clamp(selection.focus).unwrap_or(fallback),
        )?;
        Ok(())
    }

    pub(super) fn host_edit_set_text(
        &mut self,
        node: NodeHandle,
        after: impl Into<String>,
    ) -> Result<(), EngineError> {
        let after = after.into();
        let mutation = if self.page_selection.host_history.pending.is_some() {
            let before = self.text_data(node)?;
            let offset = before
                .chars()
                .zip(after.chars())
                .take_while(|(a, b)| a == b)
                .map(|(a, _)| a.len_utf8())
                .sum::<usize>();
            let suffix = before[offset..]
                .chars()
                .rev()
                .zip(after[offset..].chars().rev())
                .take_while(|(a, b)| a == b)
                .map(|(a, _)| a.len_utf8())
                .sum::<usize>();
            (before != after).then(|| Mutation::Text {
                node,
                offset,
                before: before[offset..before.len() - suffix].into(),
                after: after[offset..after.len() - suffix].into(),
            })
        } else {
            None
        };
        self.set_text(node, after)?;
        if let Some(mutation) = mutation {
            self.push_host_mutation(mutation);
        }
        Ok(())
    }

    pub(super) fn host_edit_append(
        &mut self,
        parent: NodeHandle,
        node: NodeHandle,
    ) -> Result<(), EngineError> {
        self.host_edit_place(node, Position { parent, next: None })
    }

    pub(super) fn host_edit_insert_before(
        &mut self,
        parent: NodeHandle,
        node: NodeHandle,
        next: NodeHandle,
    ) -> Result<(), EngineError> {
        self.host_edit_place(
            node,
            Position {
                parent,
                next: Some(next),
            },
        )
    }

    fn host_edit_place(&mut self, node: NodeHandle, position: Position) -> Result<(), EngineError> {
        let before = self.host_edit_position(node)?;
        self.place_host_node(node, Some(position))?;
        if before != Some(position) {
            self.push_host_mutation(Mutation::Place {
                node,
                before,
                after: Some(position),
            });
        }
        Ok(())
    }

    pub(super) fn host_edit_remove(&mut self, node: NodeHandle) -> Result<(), EngineError> {
        if self.page_selection.host_history.pending.is_none() {
            return self.remove(node);
        }
        let before = self.host_edit_position(node)?;
        self.place_host_node(node, None)?;
        self.push_host_mutation(Mutation::Place {
            node,
            before,
            after: None,
        });
        Ok(())
    }

    fn host_edit_position(&self, node: NodeHandle) -> Result<Option<Position>, EngineError> {
        self.parent(node)?
            .map(|parent| {
                Ok(Position {
                    parent,
                    next: self.next_sibling(node)?,
                })
            })
            .transpose()
    }

    fn push_host_mutation(&mut self, mutation: Mutation) {
        if let Some(pending) = &mut self.page_selection.host_history.pending {
            pending.push(mutation);
        }
    }

    fn place_host_node(
        &mut self,
        node: NodeHandle,
        position: Option<Position>,
    ) -> Result<(), EngineError> {
        if let Some(Position { parent, next }) = position {
            if let Some(next) = next.filter(|next| self.parent(*next).ok() == Some(Some(parent))) {
                self.insert_before(parent, node, next)?;
            } else {
                self.append_or_move_child(parent, node)?;
            }
            self.page_selection.host_history.parked.remove(&node);
        } else {
            self.detach(node)?;
            self.page_selection.host_history.parked.insert(node);
        }
        Ok(())
    }

    fn replay_host_mutation(
        &mut self,
        mutation: &Mutation,
        forward: bool,
    ) -> Result<(), EngineError> {
        match *mutation {
            Mutation::Text {
                node,
                offset,
                ref before,
                ref after,
            } => {
                let Ok(current) = self.text_data(node) else {
                    return Ok(());
                };
                let (from, to) = if forward {
                    (before, after)
                } else {
                    (after, before)
                };
                let range = offset..offset + from.len();
                if current.get(range.clone()) == Some(from) {
                    let mut value = current.to_owned();
                    value.replace_range(range, to);
                    self.set_text(node, value)?;
                }
            }
            Mutation::Place {
                node,
                before,
                after,
            } => {
                let (from, to) = if forward {
                    (before, after)
                } else {
                    (after, before)
                };
                if self.host_edit_position(node).ok().is_some_and(|current| {
                    current.map(|position| position.parent) == from.map(|position| position.parent)
                }) && to.is_none_or(|position| self.resolve(position.parent).is_ok())
                {
                    self.place_host_node(node, to)?;
                }
            }
        }
        Ok(())
    }

    fn collect_host_history_nodes(&mut self) -> Result<(), EngineError> {
        let history = &mut self.page_selection.host_history;
        if history.parked.is_empty() {
            return Ok(());
        }
        let mut referenced = HashSet::new();
        for transaction in history.undo.iter().chain(&history.redo) {
            for mutation in &transaction.mutations {
                if let Mutation::Place {
                    node,
                    before,
                    after,
                } = *mutation
                {
                    referenced.insert(node);
                    for position in before.into_iter().chain(after) {
                        referenced.insert(position.parent);
                        referenced.extend(position.next);
                    }
                }
            }
        }
        if let Some(composition) = &history.composition {
            for mutation in &composition.mutations {
                if let Mutation::Place {
                    node,
                    before,
                    after,
                } = *mutation
                {
                    referenced.insert(node);
                    for position in before.into_iter().chain(after) {
                        referenced.insert(position.parent);
                        referenced.extend(position.next);
                    }
                }
            }
        }
        let mut released = Vec::new();
        history.parked.retain(|node| {
            if referenced.contains(node) {
                return true;
            }
            released.push(*node);
            false
        });
        for node in released {
            if self.parent(node).ok() == Some(None) {
                self.remove(node)?;
            }
        }
        Ok(())
    }
}

impl Engine {
    /// Begin a preview without adding any history entry.
    pub fn begin_host_composition(&mut self, host: NodeHandle) -> Result<(), EngineError> {
        let original = self.host_history_selection(host)?;
        let history = &mut self.page_selection.host_history;
        history.join = false;
        history.composition = Some(HostComposition {
            host,
            original,
            first_preview: None,
            preview: None,
            text: String::new(),
            mutations: Vec::new(),
        });
        Ok(())
    }

    /// The current preview, if this host owns the active composition.
    pub fn host_composition_text(&self, host: NodeHandle) -> Option<&str> {
        self.page_selection
            .host_history
            .composition
            .as_ref()
            .filter(|c| c.host == host)
            .map(|composition| composition.text.as_str())
    }

    /// Select the old preview so that events see the range the update replaces.
    pub fn select_host_composition(&mut self, host: NodeHandle) -> Result<(), EngineError> {
        if let Some(composition) = self
            .page_selection
            .host_history
            .composition
            .as_ref()
            .filter(|c| c.host == host)
        {
            let selection = composition.preview.unwrap_or(composition.original);
            self.restore_host_history_selection(host, selection)?;
        }
        Ok(())
    }

    /// Replace the selected preview and leave a caret at its end.
    pub fn update_host_composition(
        &mut self,
        host: NodeHandle,
        text: &str,
    ) -> Result<bool, EngineError> {
        self.select_host_composition(host)?;
        let before = self.host_history_selection(host)?;
        if before.is_collapsed() && text.is_empty() {
            return Ok(false);
        }
        self.page_selection.host_history.pending = Some(Vec::new());
        let result = self.change_editing_host(host, text, None);
        let mutations = self
            .page_selection
            .host_history
            .pending
            .take()
            .unwrap_or_default();
        if result.is_err() {
            for mutation in mutations.iter().rev() {
                self.replay_host_mutation(mutation, false)?;
            }
            self.restore_host_history_selection(host, before)?;
            return result;
        }
        let after = self.host_history_selection(host)?;
        let mut anchor = after.focus;
        if !text.is_empty() && self.is_editing_text(anchor.node) {
            let value = self.text_data(anchor.node)?;
            let length = if text == " " && value[..anchor.offset].ends_with('\u{a0}') {
                '\u{a0}'.len_utf8()
            } else {
                text.len()
            };
            anchor.offset = anchor.offset.saturating_sub(length);
        }
        if let Some(composition) = &mut self.page_selection.host_history.composition {
            let preview = PageSelection {
                anchor,
                focus: after.focus,
            };
            composition.preview = Some(preview);
            composition.first_preview.get_or_insert(preview);
            composition.text = text.to_owned();
            composition.mutations.extend(mutations);
        }
        // The line under the preview is found when the frame is recorded.
        self.mark_dirty_flags(crate::InvalidationClass::Paint);
        result
    }

    /// Commit a composition as one history step, or roll back all its previews.
    pub fn finish_host_composition(
        &mut self,
        host: NodeHandle,
        commit: bool,
    ) -> Result<(), EngineError> {
        if self.host_composition_text(host).is_none() {
            return Ok(());
        }
        let composition = self
            .page_selection
            .host_history
            .composition
            .take()
            .expect("active host composition");
        self.mark_dirty_flags(crate::InvalidationClass::Paint);
        if commit {
            if !composition.mutations.is_empty() {
                let after = self.host_history_selection(host)?;
                let history = &mut self.page_selection.host_history;
                history.redo.retain(|transaction| transaction.host != host);
                history.undo.push(Transaction {
                    host,
                    before: composition.first_preview.unwrap_or(composition.original),
                    after,
                    kind: HostEditKind::Other,
                    mutations: composition.mutations,
                });
                if history.undo.len() > 100 {
                    history.undo.remove(0);
                }
            }
        } else {
            for mutation in composition.mutations.iter().rev() {
                self.replay_host_mutation(mutation, false)?;
            }
            if self.is_connected(host).unwrap_or(false) {
                if self.focused().is_some_and(|target| {
                    self.editing_host_for_typing(target).ok().flatten() == Some(host)
                }) {
                    self.restore_host_history_selection(host, composition.original)?;
                    self.reveal_editing_caret()?;
                }
            }
        }
        self.collect_host_history_nodes()?;
        Ok(())
    }
}
