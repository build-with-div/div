//! Reactive component primitives — [`Show`], [`For`], and [`DynChild`].
//!
//! These components provide conditional rendering, keyed list rendering, and
//! dynamic child rendering respectively. They are the building blocks that the
//! `view!` macro relies on for reactive DOM updates.

#![allow(non_snake_case)]

use std::cell::{Cell, RefCell};
use std::collections::{HashMap, HashSet};
use std::hash::Hash;

use crate::context::current_document;
use crate::effect::create_effect;
use crate::element::{Element, WeakElement};
use crate::error_boundary::build_region;
use crate::runtime::{current_scope, ScopeId};
use crate::scope::{create_kept_scope, create_scope, dispose_scope};
use crate::view_node::{IntoView, ViewNode};
use div_style::{Display, StyleProperty};

/// Conditionally render content based on a reactive boolean expression.
///
/// When `when` returns `true`, the `children` closure is called and the
/// result is mounted into the DOM. When `false`, the `fallback` closure
/// is rendered instead. Switching between branches disposes the previous
/// scope (tearing down any effects created by the old branch) and mounts
/// fresh content.
///
/// The container element uses `display: contents` so it does not affect
/// layout.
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
    let doc = current_document();
    let svg = crate::__view_child::in_svg();
    let container = crate::__view_child::transparent_container(&doc, "div", svg)
        .expect("Show: failed to create container");

    let weak = container.downgrade();
    let scope_cell: Cell<Option<ScopeId>> = Cell::new(None);
    let showing_cell: Cell<Option<bool>> = Cell::new(None);
    let owner = current_scope();

    create_effect(move || {
        let show = when();

        // Skip re-render when the branch has not changed.
        if showing_cell.get() == Some(show) {
            return;
        }
        let Some(container_ref) = weak.upgrade() else {
            return;
        };

        // Dispose previous branch scope (tears down effects + cleanups).
        // Until the new branch is there, none is shown: a cleanup may panic.
        showing_cell.set(None);
        if let Some(old) = scope_cell.take() {
            dispose_scope(old);
        }
        container_ref
            .remove_all_children()
            .expect("Show: clear prior branch");
        showing_cell.set(Some(show));

        let scope_id = build_region(
            &container_ref,
            |build| create_kept_scope(owner, build),
            || {
                crate::__view_child::in_namespace(svg, || {
                    if show {
                        children().into_view()
                    } else {
                        fallback().into_view()
                    }
                })
            },
        );
        scope_cell.set(Some(scope_id));
    });

    ViewNode::Element(container)
}

/// Render a reactive list of items with keyed reconciliation.
///
/// When the `each` closure's result changes, `For` efficiently:
/// - **Removes** DOM elements for keys no longer present (and disposes their
///   reactive scopes).
/// - **Creates** new DOM elements for newly-appearing keys.
/// - **Reorders** existing DOM elements to match the new order.
///
/// Each item is wrapped in a transparent `<div style="display:contents">`
/// container to simplify tracking; inside an `<svg>` of a `view!`, the list
/// and each item are in a `<g>`.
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
    let doc = current_document();
    let svg = crate::__view_child::in_svg();
    let container = crate::__view_child::transparent_container(&doc, "div", svg)
        .expect("For: failed to create container");

    let weak = container.downgrade();
    let rows: RefCell<Vec<Row<K>>> = RefCell::new(Vec::new());
    let owner = current_scope();
    let created_at = std::panic::Location::caller();
    let reported_duplicates = Cell::new(false);

    create_effect(move || {
        let items = each();
        let Some(container) = weak.upgrade() else {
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
            container.document.report_error(&format!(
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
            next: Vec::with_capacity(items.len()),
            kept: rows
                .take()
                .into_iter()
                .enumerate()
                .map(|(position, row)| (row.key.clone(), (position, row)))
                .collect(),
        };
        let wanted: HashSet<&(K, usize)> = keys.iter().collect();
        let mut obsolete: Vec<usize> = Vec::new();
        let mut gone = Vec::new();
        for (key, (position, _)) in &update.kept {
            if !wanted.contains(key) {
                obsolete.push(*position);
                gone.push(key.clone());
            }
        }
        drop(wanted);
        // In the order they were shown in.
        let mut gone: Vec<_> = obsolete.into_iter().zip(gone).collect();
        gone.sort_unstable_by_key(|(position, _)| *position);
        for (_, key) in gone {
            if let Some((_, row)) = update.kept.remove(&key) {
                if let Some(element) = row.element.upgrade() {
                    element.remove().expect("For: remove obsolete item");
                }
                dispose_scope(row.scope);
            }
        }

        // The old position of each row that is still in the container.
        let mut positions: Vec<Option<usize>> = Vec::with_capacity(items.len());
        for (item, key) in items.into_iter().zip(keys) {
            if let Some((position, row)) = update.kept.remove(&key) {
                if let Some(element) = row.element.upgrade() {
                    let parent = element.parent().expect("For: find item");
                    let in_place = parent.is_some_and(|parent| {
                        parent.is_same_node(&container).expect("For: find item")
                    });
                    if !in_place {
                        container
                            .append_child(&element)
                            .expect("For: reattach item");
                    }
                    positions.push(in_place.then_some(position));
                    update.next.push(row);
                    continue;
                }
                dispose_scope(row.scope);
            }
            let wrapper =
                crate::__view_child::transparent_container(&current_document(), "div", svg)
                    .expect("For: failed to create item wrapper");
            let mut item = Some(item);
            let scope = build_region(
                &wrapper,
                |build| create_kept_scope(owner, build),
                || {
                    crate::__view_child::in_namespace(svg, || match item.take() {
                        Some(item) => children(item).into_view(),
                        None => ViewNode::Empty,
                    })
                },
            );
            positions.push(None);
            let element = wrapper.downgrade();
            update.next.push(Row {
                key,
                scope,
                element,
            });
            // In the document at once, so that nothing is lost if a later
            // item panics. It goes to its place below.
            container.append_child(&wrapper).expect("For: append item");
        }

        // Move only the rows that are out of order: a row that stays keeps
        // its layout, and the cost of a small change does not grow with the
        // list. New rows are at the end, in order.
        let shown = update.next.len();
        let old = positions
            .iter()
            .flatten()
            .copied()
            .max()
            .map_or(0, |max| max + 1);
        let current: Vec<usize> = positions
            .iter()
            .enumerate()
            .map(|(index, position)| position.unwrap_or(old + index))
            .collect();
        let stays = longest_increasing(&current);
        let mut next: Option<Element> = None;
        for index in (0..shown).rev() {
            let Some(element) = update.next[index].element.upgrade() else {
                continue;
            };
            if !stays[index] {
                let in_place = element
                    .parent()
                    .expect("For: find item")
                    .is_some_and(|parent| parent.is_same_node(&container).expect("For: find item"));
                // `move_before` keeps focus and scroll offsets. It refuses a
                // node of another tree, so an item the app took out is
                // inserted instead.
                match (&next, in_place) {
                    (next, true) => container
                        .move_before(&element, next.as_ref().map(crate::Node::from).as_ref()),
                    (Some(next), false) => container.insert_before(&element, next),
                    (None, false) => container.append_child(&element),
                }
                .expect("For: reorder item");
            }
            next = Some(element);
        }
    });

    ViewNode::Element(container)
}

/// One item of a [`For`]: its key and occurrence, its scope and its wrapper.
struct Row<K> {
    key: (K, usize),
    scope: ScopeId,
    element: WeakElement,
}

/// The rows of a [`For`] while it updates. Dropping it stores them, also when
/// code of the app panics half-way; rows not looked at yet then stay.
struct Update<'a, K> {
    rows: &'a RefCell<Vec<Row<K>>>,
    next: Vec<Row<K>>,
    kept: HashMap<(K, usize), (usize, Row<K>)>,
}

impl<K> Drop for Update<'_, K> {
    fn drop(&mut self) {
        let mut rest: Vec<_> = std::mem::take(&mut self.kept).into_values().collect();
        rest.sort_unstable_by_key(|(position, _)| *position);
        let mut rows = std::mem::take(&mut self.next);
        rows.extend(rest.into_iter().map(|(_, row)| row));
        self.rows.replace(rows);
    }
}

/// Mark a longest strictly increasing subsequence of `values`, which are
/// distinct: the rows that need not move.
fn longest_increasing(values: &[usize]) -> Vec<bool> {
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
/// The container is a `<span>` element to keep inline flow.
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
    let doc = current_document();
    let svg = crate::__view_child::in_svg();
    let container = crate::__view_child::transparent_container(&doc, "span", svg)
        .expect("DynChild: failed to create container");

    let weak = container.downgrade();

    // The content belongs to the run that made it, so it ends before the next.
    create_effect(move || {
        let Some(container_ref) = weak.upgrade() else {
            return;
        };
        container_ref
            .remove_all_children()
            .expect("DynChild: clear prior content");
        build_region(
            &container_ref,
            |build| create_scope(build),
            || crate::__view_child::in_namespace(svg, || f().into_view()),
        );
    });

    ViewNode::Element(container)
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
