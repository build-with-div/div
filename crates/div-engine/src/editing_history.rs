//! Reversible authored mutations made by editing-host defaults. Programmatic
//! changes take the ordinary engine APIs and never write to this journal.

use super::*;
use crate::PageSelection;
use std::collections::HashSet;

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
        if !result? || mutations.is_empty() {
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
                    (HostEditKind::Typing, HostEditKind::Typing) => true,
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
            return Ok(selection);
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
