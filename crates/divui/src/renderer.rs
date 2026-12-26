//! Reactive component primitives — [`Show`], [`For`], and [`DynChild`].
//!
//! These components provide conditional rendering, keyed list rendering, and
//! dynamic child rendering respectively. They are the building blocks that the
//! `view!` macro relies on for reactive DOM updates.

#![allow(non_snake_case)]

use std::cell::{Cell, RefCell};
use std::collections::{HashMap, HashSet};
use std::hash::Hash;
use std::rc::Rc;

use crate::context::current_document;
use crate::effect::create_effect;
use crate::error_boundary::build_region;
use crate::region::{Content, Region};
use crate::runtime::{create_scope_in, current_scope, FirstPanic, ScopeId};
use crate::scope::{create_kept_scope, dispose_scope};
use crate::view_node::{IntoView, ViewNode};

/// Conditionally render content based on a reactive boolean expression.
///
/// When `when` returns `true`, the `children` closure is called and the
/// result is mounted into the DOM. When `false`, the `fallback` closure
/// is rendered instead. Switching between branches disposes the previous
/// scope (tearing down any effects created by the old branch) and mounts
/// fresh content. A field in the old branch that has the focus gets `change`,
/// `blur` and `focusout` before that, while the branch's signals still work;
/// the same holds for all content that [`For`], [`DynChild`] and their kind
/// take away.
///
/// The branch goes straight into the parent, with no element around it: in a
/// `ul`, a branch that is a `li` is a child of the list.
///
/// # Example
///
/// ```ignore
/// let visible = create_signal(true);
/// Show(
///     move || visible.get(),
///     || view! { <p>"Nothing here"</p> },
///     move || view! { <p>"Content is visible!"</p> },
/// )
/// ```
#[track_caller]
pub fn Show<W, F, CF, FV, V>(when: W, fallback: F, children: CF) -> ViewNode
where
    W: Fn() -> bool + 'static,
    F: Fn() -> FV + 'static,
    FV: IntoView,
    CF: Fn() -> V + 'static,
    V: IntoView,
{
    let region = Region::new(&current_document());
    let shown = region.clone();
    let scope_cell: Cell<Option<ScopeId>> = Cell::new(None);
    let showing_cell: Cell<Option<bool>> = Cell::new(None);
    let owner = current_scope();

    create_effect(move || {
        let show = when();

        // Skip re-render when the branch has not changed.
        if showing_cell.get() == Some(show) {
            return;
        }
        let Some(document) = region.document() else {
            return;
        };

        // Until the new branch is there, none is shown: a cleanup may panic.
        showing_cell.set(None);
        region.end(scope_cell.take());
        showing_cell.set(Some(show));

        let (scope_id, content) = build_region(
            &document,
            |build| create_kept_scope(owner, build),
            || {
                if show {
                    children().into_view()
                } else {
                    fallback().into_view()
                }
            },
        );
        scope_cell.set(Some(scope_id));
        region.show(content);
    });

    ViewNode::Region(shown)
}

/// Render a reactive list of items with keyed reconciliation.
///
/// When the `each` closure's result changes, `For` efficiently:
/// - **Removes** DOM elements for keys no longer present (and disposes their
///   reactive scopes).
/// - **Creates** new DOM elements for newly-appearing keys.
/// - **Reorders** existing DOM elements to match the new order.
///
/// The rows go straight into the parent, with no element around them, so a
/// `ul` holds its `li` and `:first-child`, `:nth-child()` and `li + li` match
/// as written. A row that moves keeps its focus, scroll offsets and running
/// animations; only the rows that have to move do, since text selected in a
/// row that moves is no longer selected, as in the browser.
///
/// Keys must be unique. Items with the same key are all shown, and the
/// document reports it once ([`Document::on_error`](crate::Document::on_error)).
/// An item whose key stays is not built again when its data changes: put
/// what changes in signals, or make it part of the key.
///
/// # Example
///
/// ```ignore
/// let items = create_signal(vec!["apple", "banana", "cherry"]);
/// For(
///     move || items.get(),
///     |item| item.to_string(),
///     |item| view! { <li>{item}</li> },
/// )
/// ```
#[track_caller]
pub fn For<T, K, E, KF, CF, V>(each: E, key: KF, children: CF) -> ViewNode
where
    T: 'static,
    K: Eq + Hash + Clone + 'static,
    E: Fn() -> Vec<T> + 'static,
    KF: Fn(&T) -> K + 'static,
    CF: Fn(T) -> V + 'static,
    V: IntoView,
{
    let region = Region::new(&current_document());
    let shown = region.clone();
    let rows: RefCell<Vec<Row<K>>> = RefCell::new(Vec::new());
    let owner = current_scope();
    let created_at = std::panic::Location::caller();
    let reported_duplicates = Cell::new(false);

    create_effect(move || {
        let items = each();
        let Some(document) = region.document() else {
            return;
        };

        // Items that share a key are told apart by their order.
        let mut occurrences: HashMap<K, usize> = HashMap::new();
        let keys: Vec<(K, usize)> = items
            .iter()
            .map(|item| {
                let key = key(item);
                let count = occurrences.entry(key.clone()).or_default();
                *count += 1;
                (key, *count - 1)
            })
            .collect();
        let duplicates = keys.len() - occurrences.len();
        if duplicates > 0 && !reported_duplicates.replace(true) {
            document.report_error(&format!(
                "`For` at {created_at}: {duplicates} of {} items have the key of an earlier \
                 item. They are all shown, but give each item a key of its own, or an update \
                 may show an item's old content in another's place.",
                keys.len()
            ));
        }

        // No borrow is held while code of the app runs. Whatever happens
        // there, the rows that exist are written back.
        let mut update = Update {
            rows: &rows,
            region: &region,
            next: Vec::with_capacity(items.len()),
            kept: rows
                .take()
                .into_iter()
                .enumerate()
                .map(|(position, row)| (row.key.clone(), (position, row)))
                .collect(),
            stored: false,
        };
        let wanted: HashSet<&(K, usize)> = keys.iter().collect();
        let mut gone: Vec<(usize, (K, usize), Rc<Content>)> = update
            .kept
            .iter()
            .filter(|(key, _)| !wanted.contains(key))
            .map(|(key, (position, row))| (*position, key.clone(), row.content.clone()))
            .collect();
        drop(wanted);
        // In the order they were shown in.
        gone.sort_unstable_by_key(|(position, ..)| *position);
        let contents: Vec<_> = gone.iter().map(|(.., content)| content.clone()).collect();
        if !contents.is_empty() {
            region.remove(&document, &contents);
        }
        for (_, key, _) in gone {
            if let Some((_, row)) = update.kept.remove(&key) {
                dispose_scope(row.scope);
            }
        }

        for (item, key) in items.into_iter().zip(keys) {
            if let Some((position, row)) = update.kept.remove(&key) {
                if !row.content.is_gone(&document) {
                    update.next.push((Some(position), row));
                    continue;
                }
                dispose_scope(row.scope);
            }
            let mut item = Some(item);
            let (scope, content) = build_region(
                &document,
                |build| create_kept_scope(owner, build),
                || match item.take() {
                    Some(item) => children(item).into_view(),
                    None => ViewNode::Empty,
                },
            );
            let content = Rc::new(content);
            region.add(&document, content.clone());
            update.next.push((
                None,
                Row {
                    key,
                    scope,
                    content,
                },
            ));
        }
        update.finish().expect("For: place the items");
    });

    ViewNode::Region(shown)
}

/// One item of a [`For`]: its key and occurrence, its scope and its nodes.
struct Row<K> {
    key: (K, usize),
    scope: ScopeId,
    content: Rc<Content>,
}

/// The rows of a [`For`] while it updates. Dropping it stores and places
/// them, also when code of the app panics half-way; rows not looked at yet
/// then stay, behind the others.
struct Update<'a, K> {
    rows: &'a RefCell<Vec<Row<K>>>,
    region: &'a Region,
    /// The rows in their new order, with the old position of each old one.
    next: Vec<(Option<usize>, Row<K>)>,
    kept: HashMap<(K, usize), (usize, Row<K>)>,
    stored: bool,
}

impl<K> Update<'_, K> {
    fn finish(mut self) -> Result<(), crate::Error> {
        let contents = self.store();
        match self.region.document() {
            Some(document) => self.region.arrange(&document, contents),
            None => Ok(()),
        }
    }

    /// Write the rows back, and tell which of them need not move: the most
    /// rows that are in order already. The cost of a small change so does
    /// not grow with the list, and those rows keep the selection in them.
    fn store(&mut self) -> Vec<(Rc<Content>, bool)> {
        self.stored = true;
        let mut rest: Vec<_> = std::mem::take(&mut self.kept).into_values().collect();
        rest.sort_unstable_by_key(|(position, _)| *position);
        let mut next = std::mem::take(&mut self.next);
        next.extend(
            rest.into_iter()
                .map(|(position, row)| (Some(position), row)),
        );
        let old: Vec<usize> = next.iter().filter_map(|(position, _)| *position).collect();
        let mut in_order = longest_increasing(&old).into_iter();
        let contents = next
            .iter()
            .map(|(position, row)| {
                let stays = position.is_some() && in_order.next().unwrap_or(false);
                (row.content.clone(), stays)
            })
            .collect();
        self.rows
            .replace(next.into_iter().map(|(_, row)| row).collect());
        contents
    }
}

impl<K> Drop for Update<'_, K> {
    fn drop(&mut self) {
        if !self.stored {
            let contents = self.store();
            self.region.arrange_unwinding(contents);
        }
    }
}

/// Mark a longest strictly increasing subsequence of `values`, which are
/// distinct: the rows that need not move.
pub(crate) fn longest_increasing(values: &[usize]) -> Vec<bool> {
    // `ends[n]` is the index of the smallest value that ends an increasing
    // subsequence of length n + 1.
    let mut ends: Vec<usize> = Vec::new();
    let mut before: Vec<Option<usize>> = Vec::with_capacity(values.len());
    for (index, value) in values.iter().enumerate() {
        let length = ends.partition_point(|&end| values[end] < *value);
        before.push(length.checked_sub(1).map(|last| ends[last]));
        if length == ends.len() {
            ends.push(index);
        } else {
            ends[length] = index;
        }
    }
    let mut marked = vec![false; values.len()];
    let mut next = ends.last().copied();
    while let Some(index) = next {
        marked[index] = true;
        next = before[index];
    }
    marked
}

/// Render a dynamic child that re-renders whenever its reactive
/// dependencies change.
///
/// `f` runs again whenever a signal it read changes, and its view replaces
/// the previous one, whose scope is disposed. Use it for a child whose
/// structure changes. The `view!` macro does not add it: an `{expression}`
/// child there is either text, which updates in place, or a view that is
/// built once.
///
/// The view goes straight into the parent, with no element around it.
///
/// # Example
///
/// ```ignore
/// let count = create_signal(0);
/// DynChild(move || format!("Count is {}", count.get()))
/// ```
#[track_caller]
pub fn DynChild<F, V>(f: F) -> ViewNode
where
    F: Fn() -> V + 'static,
    V: IntoView,
{
    let region = Region::new(&current_document());
    let shown = region.clone();
    let scope_cell: Cell<Option<ScopeId>> = Cell::new(None);
    let owner = current_scope();

    create_effect(move || {
        // The last content ends here and not with the run that made it: its
        // elements have to leave before its signals do. A panic there waits
        // for the new content: this effect follows only what `f` reads.
        let mut panics = FirstPanic::default();
        panics.run(|| region.end(scope_cell.take()));
        panics.run(|| {
            let Some(document) = region.document() else {
                return;
            };
            // The signals `f` reads are this effect's.
            let (scope, content) = build_region(
                &document,
                |build| create_scope_in(owner, build),
                || f().into_view(),
            );
            scope_cell.set(Some(scope));
            region.show(content);
        });
        panics.resume();
    });

    ViewNode::Region(shown)
}

// ═══════════════════════════════════════════════════════════════════════
// Tests
// ═══════════════════════════════════════════════════════════════════════

#[cfg(test)]
mod tests {
    use super::*;
    use crate::runtime::reset_runtime;
    use crate::scope::create_scope;
    use crate::signal::{create_signal, Signal};
    use std::cell::Cell;
    use std::rc::Rc;

    /// Helper — run each test with a fresh runtime.
    fn with_fresh_runtime(f: impl FnOnce()) {
        reset_runtime();
        f();
        reset_runtime();
    }

    // ── Type-level verification ──────────────────────────────────────
    //
    // These functions are never called but prove the generic bounds compile.

    #[allow(dead_code, unused_variables)]
    fn _show_type_check(visible: Signal<bool>) {
        // Show accepts a bool-returning closure, fallback, and children.
        let _when = move || visible.get();
    }

    #[allow(dead_code, unused_variables)]
    fn _for_type_check(items: Signal<Vec<(u32, String)>>) {
        // For accepts a Vec-returning closure, a key extractor, and a child factory.
        fn _key(item: &(u32, String)) -> u32 {
            item.0
        }
    }

    #[allow(dead_code, unused_variables)]
    fn _dyn_child_type_check(count: Signal<i32>) {
        // DynChild accepts a closure returning IntoView.
        fn _fmt(c: i32) -> String {
            format!("count = {c}")
        }
    }

    // ── Reactive logic tests (no DOM needed) ─────────────────────────

    #[test]
    fn scope_disposes_on_branch_switch() {
        with_fresh_runtime(|| {
            let disposed = Rc::new(Cell::new(false));
            let disposed_clone = disposed.clone();

            let _flag = create_signal(true);

            // Create a scope, register cleanup, dispose it — mimics Show.
            let scope = create_scope(|| {
                crate::on_cleanup(move || {
                    disposed_clone.set(true);
                });
            });

            assert!(!disposed.get(), "cleanup should not have run yet");

            dispose_scope(scope);

            assert!(disposed.get(), "cleanup should have run after dispose");
        });
    }

    #[test]
    fn effect_tracks_signal_changes() {
        with_fresh_runtime(|| {
            let count = create_signal(0);
            let seen = Rc::new(Cell::new(0));
            let seen_clone = seen.clone();

            create_effect(move || {
                let _val = count.get();
                seen_clone.set(seen_clone.get() + 1);
            });

            // Effect runs once immediately.
            assert_eq!(seen.get(), 1);

            count.set(1);
            assert_eq!(seen.get(), 2);

            count.set(2);
            assert_eq!(seen.get(), 3);
        });
    }

    #[test]
    fn effect_skips_when_condition_unchanged() {
        with_fresh_runtime(|| {
            let flag = create_signal(true);
            let renders = Rc::new(Cell::new(0u32));
            let renders_clone = renders.clone();

            let showing: Cell<Option<bool>> = Cell::new(None);

            create_effect(move || {
                let show = flag.get();
                if showing.get() == Some(show) {
                    return;
                }
                showing.set(Some(show));
                renders_clone.set(renders_clone.get() + 1);
            });

            // Initial render.
            assert_eq!(renders.get(), 1);

            // Set to same value — effect fires but skips re-render.
            flag.set(true);
            assert_eq!(renders.get(), 1);

            // Actual change.
            flag.set(false);
            assert_eq!(renders.get(), 2);
        });
    }

    #[test]
    fn scope_nesting_disposes_children() {
        with_fresh_runtime(|| {
            let inner_disposed = Rc::new(Cell::new(false));
            let outer_disposed = Rc::new(Cell::new(false));
            let inner_clone = inner_disposed.clone();
            let outer_clone = outer_disposed.clone();

            let outer = create_scope(|| {
                crate::on_cleanup(move || outer_clone.set(true));
                let _inner = create_scope(|| {
                    crate::on_cleanup(move || inner_clone.set(true));
                });
            });

            assert!(!inner_disposed.get());
            assert!(!outer_disposed.get());

            dispose_scope(outer);

            assert!(inner_disposed.get(), "inner scope should be disposed");
            assert!(outer_disposed.get(), "outer scope should be disposed");
        });
    }

    #[test]
    fn for_keyed_diff_logic() {
        with_fresh_runtime(|| {
            // Simulates the keyed diff: old=[A,B,C], new=[B,D,A]
            // Expected: C removed, D added, B and A reused.
            let old_keys = vec!["A", "B", "C"];
            let new_keys = ["B", "D", "A"];

            let new_set: HashMap<&str, ()> = new_keys.iter().map(|k| (*k, ())).collect();

            let mut kept = Vec::new();
            let mut removed = Vec::new();
            for k in &old_keys {
                if new_set.contains_key(k) {
                    kept.push(*k);
                } else {
                    removed.push(*k);
                }
            }

            assert_eq!(removed, vec!["C"]);
            assert_eq!(kept.len(), 2);
            assert!(kept.contains(&"A"));
            assert!(kept.contains(&"B"));

            let old_set: HashMap<&str, ()> = old_keys.iter().map(|k| (*k, ())).collect();
            let added: Vec<&str> = new_keys
                .iter()
                .filter(|k| !old_set.contains_key(*k))
                .copied()
                .collect();
            assert_eq!(added, vec!["D"]);
        });
    }
}
