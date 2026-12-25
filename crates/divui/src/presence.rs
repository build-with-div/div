//! Children that stay mounted after they are removed, until they have
//! animated out: [`PresenceFor`], [`PresenceShow`] and [`use_presence`].
//!
//! [`For`](crate::renderer::For) and [`Show`](crate::renderer::Show) unmount
//! a removed child at once. Here a removed child keeps its elements and its
//! scope while something inside it holds it: a component calls
//! [`use_presence`], takes a [`PresenceHold`], watches
//! [`Presence::is_present`], and releases the hold once its exit animation
//! has ended. A child that nothing holds is removed at once.

#![allow(non_snake_case)]

use std::cell::{Cell, RefCell};
use std::hash::Hash;
use std::rc::{Rc, Weak};

use crate::context::current_document;
use crate::effect::create_effect;
use crate::element::{Element, WeakElement};
use crate::node::Node;
use crate::runtime::{current_scope, ScopeId};
use crate::scope::{create_kept_scope, dispose_scope};
use crate::signal::{create_signal, Signal};
use crate::view_node::{mount_view, IntoView, ViewNode};
use crate::{provide_context, use_context};
use div_style::{Display, StyleProperty};

/// When a [`PresenceFor`] builds new children while others are leaving.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum PresenceMode {
    /// At once: old and new children are mounted together.
    #[default]
    Sync,
    /// Once every leaving child is gone.
    Wait,
}

/// Whether the child a component belongs to is still wanted. It comes from
/// [`use_presence`].
#[derive(Clone)]
pub struct Presence(Rc<Inner>);

struct Inner {
    present: Signal<bool>,
    leaving: Cell<bool>,
    holds: RefCell<Vec<Hold>>,
    next_hold: Cell<u64>,
    /// Unmounts the child.
    unmount: Box<dyn Fn()>,
}

struct Hold {
    id: u64,
    released: bool,
}

impl Presence {
    /// `false` from the moment the child is removed from its list. It is a
    /// signal read: an effect that calls it runs again when the child leaves
    /// and when a leaving child is wanted again.
    pub fn is_present(&self) -> bool {
        self.0.present.try_get().unwrap_or(false)
    }

    /// Keep the child mounted after its removal until the hold is released
    /// or dropped. A child that comes back and leaves again waits again for
    /// every hold that still exists.
    pub fn hold(&self) -> PresenceHold {
        let id = self.0.next_hold.get();
        self.0.next_hold.set(id + 1);
        self.0.holds.borrow_mut().push(Hold {
            id,
            released: false,
        });
        PresenceHold {
            presence: Rc::downgrade(&self.0),
            id,
        }
    }

    fn leave(&self) {
        self.0.leaving.set(true);
        for hold in self.0.holds.borrow_mut().iter_mut() {
            hold.released = false;
        }
        self.0.present.set(false);
        self.0.unmount_if_released();
    }

    fn come_back(&self) {
        self.0.leaving.set(false);
        self.0.present.set(true);
    }
}

impl Inner {
    fn unmount_if_released(&self) {
        let released = self.holds.borrow().iter().all(|hold| hold.released);
        if self.leaving.get() && released {
            (self.unmount)();
        }
    }
}

/// Keeps a removed child mounted. See [`Presence::hold`].
pub struct PresenceHold {
    presence: Weak<Inner>,
    id: u64,
}

impl PresenceHold {
    /// The exit is over: the child unmounts when no other hold is left. It
    /// does nothing while the child is present.
    pub fn release(&self) {
        let Some(presence) = self.presence.upgrade() else {
            return;
        };
        if !presence.leaving.get() {
            return;
        }
        for hold in presence.holds.borrow_mut().iter_mut() {
            hold.released |= hold.id == self.id;
        }
        presence.unmount_if_released();
    }
}

impl Drop for PresenceHold {
    fn drop(&mut self) {
        if let Some(presence) = self.presence.upgrade() {
            presence
                .holds
                .borrow_mut()
                .retain(|hold| hold.id != self.id);
            presence.unmount_if_released();
        }
    }
}

/// The [`Presence`] of the nearest [`PresenceFor`] or [`PresenceShow`] child
/// around the current component, or `None` outside of one.
pub fn use_presence() -> Option<Presence> {
    use_context::<Presence>()
}

struct Item<K> {
    id: u64,
    key: K,
    scope: ScopeId,
    wrapper: WeakElement,
    presence: Presence,
}

struct List<K> {
    items: RefCell<Vec<Item<K>>>,
    next_id: Cell<u64>,
    /// Changes when the last leaving child is gone, for `Wait`.
    settled: Signal<u64>,
}

impl<K> List<K> {
    fn is_leaving(&self) -> bool {
        self.items
            .borrow()
            .iter()
            .any(|item| item.presence.0.leaving.get())
    }

    fn unmount(&self, id: u64) {
        let item = {
            let mut items = self.items.borrow_mut();
            let Some(index) = items.iter().position(|item| item.id == id) else {
                return;
            };
            items.remove(index)
        };
        dispose_scope(item.scope);
        if let Some(wrapper) = item.wrapper.upgrade() {
            wrapper.remove().expect("PresenceFor: remove a child");
        }
        if !self.is_leaving() && self.settled.try_get().is_some() {
            self.settled.update(|count| *count += 1);
        }
    }
}

/// Where each child belongs, as indices into the old order. `leaving` says
/// which old children leave, and `wanted` lists the others in their new
/// order. A leaving child stays behind the child it followed.
fn merged_order(leaving: &[bool], wanted: Vec<usize>) -> Vec<usize> {
    let mut order = wanted;
    for index in (0..leaving.len()).filter(|index| leaving[*index]) {
        let at = match index.checked_sub(1) {
            None => 0,
            Some(before) => order
                .iter()
                .position(|entry| *entry == before)
                .map_or(order.len(), |place| place + 1),
        };
        order.insert(at, index);
    }
    order
}

/// A keyed list, as [`For`](crate::renderer::For), whose removed children
/// stay mounted until their [holds](Presence::hold) are released.
///
/// A leaving child keeps its place behind the child it followed. When its key
/// comes back before it is gone, the same child stays. Of children with equal
/// keys the first is shown.
///
/// ```ignore
/// PresenceFor(
///     move || toasts.get(),
///     |toast| toast.id,
///     |toast| view! { <Toast toast={toast}/> },
///     PresenceMode::Sync,
/// )
/// ```
#[track_caller]
pub fn PresenceFor<T, K, E, KF, CF, V>(
    each: E,
    key: KF,
    children: CF,
    mode: PresenceMode,
) -> ViewNode
where
    T: 'static,
    K: Eq + Hash + Clone + 'static,
    E: Fn() -> Vec<T> + 'static,
    KF: Fn(&T) -> K + 'static,
    CF: Fn(T) -> V + 'static,
    V: IntoView,
{
    let container = transparent_element();
    let weak = container.downgrade();
    let owner = current_scope();
    let list = Rc::new(List {
        items: RefCell::new(Vec::<Item<K>>::new()),
        next_id: Cell::new(0),
        settled: create_signal(0),
    });

    create_effect(move || {
        let data = each();
        if mode == PresenceMode::Wait {
            list.settled.get();
        }
        let Some(container) = weak.upgrade() else {
            return;
        };

        let mut keys: Vec<K> = Vec::with_capacity(data.len());
        let mut wanted: Vec<T> = Vec::with_capacity(data.len());
        for item in data {
            let key = key(&item);
            if !keys.contains(&key) {
                keys.push(key);
                wanted.push(item);
            }
        }

        let (mut returning, mut leaving) = (Vec::new(), Vec::new());
        for item in list.items.borrow().iter() {
            match (keys.contains(&item.key), item.presence.0.leaving.get()) {
                (true, true) => returning.push(item.presence.clone()),
                (false, false) => leaving.push(item.presence.clone()),
                _ => {}
            }
        }
        returning.iter().for_each(Presence::come_back);
        leaving.iter().for_each(Presence::leave);

        // In `Wait` mode the run that follows the last removal builds the rest.
        let build = mode == PresenceMode::Sync || !list.is_leaving();
        let first_new = list.items.borrow().len();
        for (key, item) in keys.iter().zip(wanted) {
            let known = list.items.borrow().iter().any(|old| old.key == *key);
            if known || !build {
                continue;
            }
            let item = build_child(&list, owner, key.clone(), || children(item).into_view());
            if let Some(wrapper) = item.wrapper.upgrade() {
                container
                    .append_child(&wrapper)
                    .expect("PresenceFor: append a child");
            }
            list.items.borrow_mut().push(item);
        }

        let mut items = list.items.borrow_mut();
        let old = std::mem::take(&mut *items);
        let gone: Vec<bool> = old
            .iter()
            .take(first_new)
            .map(|item| item.presence.0.leaving.get())
            .collect();
        let order = keys
            .iter()
            .filter_map(|key| old.iter().position(|item| item.key == *key))
            .collect();
        let mut old: Vec<Option<Item<K>>> = old.into_iter().map(Some).collect();
        *items = merged_order(&gone, order)
            .into_iter()
            .filter_map(|index| old[index].take())
            .collect();
        place(&container, &items);
    });

    ViewNode::Element(container)
}

/// Build one child in a scope that lives until the child is unmounted.
fn build_child<K: 'static>(
    list: &Rc<List<K>>,
    owner: Option<ScopeId>,
    key: K,
    view: impl FnOnce() -> ViewNode,
) -> Item<K> {
    let id = list.next_id.get();
    list.next_id.set(id + 1);
    let wrapper = transparent_element();
    let mut presence = None;
    let scope = create_kept_scope(owner, || {
        let weak = Rc::downgrade(list);
        let handle = Presence(Rc::new(Inner {
            present: create_signal(true),
            leaving: Cell::new(false),
            holds: RefCell::default(),
            next_hold: Cell::new(0),
            unmount: Box::new(move || {
                if let Some(list) = weak.upgrade() {
                    list.unmount(id);
                }
            }),
        }));
        provide_context(handle.clone());
        presence = Some(handle);
        mount_view(&wrapper, view());
    });
    Item {
        id,
        key,
        scope,
        wrapper: wrapper.downgrade(),
        presence: presence.expect("the scope ran"),
    }
}

/// Put the children in order, moving only those out of place.
fn place<K>(container: &Element, items: &[Item<K>]) {
    let mut after: Option<Element> = None;
    for wrapper in items.iter().rev().filter_map(|item| item.wrapper.upgrade()) {
        let next = wrapper.next_sibling().expect("PresenceFor: find a child");
        let in_place = match (&next, &after) {
            (None, None) => true,
            (Some(next), Some(after)) => {
                next.is_same_node(after).expect("PresenceFor: find a child")
            }
            _ => false,
        };
        if !in_place {
            let before = after.as_ref().map(Node::from);
            container
                .move_before(&wrapper, before.as_ref())
                .expect("PresenceFor: move a child");
        }
        after = Some(wrapper);
    }
}

fn transparent_element() -> Element {
    let element =
        Element::create(&current_document(), "div").expect("PresenceFor: create an element");
    element
        .set_property(StyleProperty::Display, Display::Contents.into())
        .expect("PresenceFor: set transparent layout");
    element
}

/// Show a view while `when` is true, as [`Show`](crate::renderer::Show), and
/// keep it mounted afterwards until its [holds](Presence::hold) are released.
#[track_caller]
pub fn PresenceShow<W, CF, V>(when: W, children: CF) -> ViewNode
where
    W: Fn() -> bool + 'static,
    CF: Fn() -> V + 'static,
    V: IntoView,
{
    PresenceFor(
        move || if when() { vec![()] } else { Vec::new() },
        |()| (),
        move |()| children(),
        PresenceMode::Sync,
    )
}

#[cfg(test)]
mod tests {
    use super::merged_order;

    #[test]
    fn a_leaving_child_stays_behind_the_child_it_followed() {
        // Old: a b c d; b and c leave; new: d a e, with e built last.
        assert_eq!(
            merged_order(&[false, true, true, false], vec![3, 0, 4]),
            [3, 0, 1, 2, 4]
        );
        assert_eq!(merged_order(&[true, true], vec![]), [0, 1]);
        assert_eq!(merged_order(&[true, false], vec![2, 1]), [0, 2, 1]);
    }
}
