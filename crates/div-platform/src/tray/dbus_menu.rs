//! A tray icon's menu on D-Bus, as the panel reads it: the interface
//! `com.canonical.dbusmenu`, by which the panel draws the menu itself.
//!
//! The menu is a tree of numbered nodes with the root 0. The panel asks for
//! the layout and the properties of nodes, and sends an event when the user
//! chooses one. A property that has its default value is left out, except
//! `enabled`: a panel may keep an item it has and take over only what it is
//! given, and then an item that was disabled would stay so.

use super::{Notify, TrayEvent, TrayId};
use crate::MenuEntry;
use std::collections::HashMap;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use zbus::fdo;
use zbus::zvariant::Value;

pub(super) const PATH: &str = "/MenuBar";
pub(super) const INTERFACE: &str = "com.canonical.dbusmenu";

type Properties = HashMap<String, Value<'static>>;
/// A node, its properties and its children, each child in a variant.
type Layout = (i32, Properties, Vec<Value<'static>>);

enum Kind {
    Root,
    Submenu {
        label: String,
        enabled: bool,
    },
    Item {
        /// What the app calls it.
        id: u32,
        label: String,
        enabled: bool,
        checked: Option<bool>,
    },
    Separator,
}

struct Node {
    kind: Kind,
    children: Vec<i32>,
}

/// A menu as numbered nodes.
pub(super) struct Tree {
    /// The root, then the entries from top to bottom, submenus before their
    /// content.
    nodes: Vec<Node>,
    /// The number of `nodes[1]`.
    first: i32,
    revision: u32,
}

impl Tree {
    pub(super) fn new(entries: &[MenuEntry]) -> Self {
        Self::numbered(entries, 1, 1)
    }

    /// The tree for `entries`, which replaces this one. The nodes keep their
    /// numbers when only labels and states differ, so an open menu stays as
    /// it is. Otherwise they get new ones: a choice that is still on its way
    /// then finds nothing, not another item.
    pub(super) fn replace(&mut self, entries: &[MenuEntry]) {
        let revision = self.revision.wrapping_add(1);
        let mut next = Self::numbered(entries, self.first, revision);
        if !self.has_shape_of(&next) {
            let after = i64::from(self.first) + self.nodes.len() as i64;
            let last = after + next.nodes.len() as i64;
            let first = if last < i64::from(i32::MAX) {
                after as i32
            } else {
                1
            };
            next = Self::numbered(entries, first, revision);
        }
        *self = next;
    }

    pub(super) fn revision(&self) -> u32 {
        self.revision
    }

    fn numbered(entries: &[MenuEntry], first: i32, revision: u32) -> Self {
        let mut tree = Self {
            nodes: vec![Node {
                kind: Kind::Root,
                children: Vec::new(),
            }],
            first,
            revision,
        };
        tree.nodes[0].children = tree.add(entries);
        tree
    }

    fn add(&mut self, entries: &[MenuEntry]) -> Vec<i32> {
        let mut added = Vec::with_capacity(entries.len());
        for entry in entries {
            let index = self.nodes.len();
            let (kind, inside): (_, &[MenuEntry]) = match entry {
                MenuEntry::Submenu {
                    label,
                    enabled,
                    entries,
                } => (
                    Kind::Submenu {
                        label: underscored(label),
                        enabled: *enabled,
                    },
                    entries,
                ),
                MenuEntry::Item {
                    id,
                    label,
                    enabled,
                    checked,
                    ..
                } => (
                    Kind::Item {
                        id: *id,
                        label: underscored(label),
                        enabled: *enabled,
                        checked: *checked,
                    },
                    &[],
                ),
                MenuEntry::Separator => (Kind::Separator, &[]),
            };
            self.nodes.push(Node {
                kind,
                children: Vec::new(),
            });
            let children = self.add(inside);
            self.nodes[index].children = children;
            added.push(self.first + index as i32 - 1);
        }
        added
    }

    fn has_shape_of(&self, other: &Self) -> bool {
        let same = |(one, two): (&Node, &Node)| {
            one.children == two.children
                && match (&one.kind, &two.kind) {
                    // A check mark cannot be taken back from a node.
                    (Kind::Item { checked: one, .. }, Kind::Item { checked: two, .. }) => {
                        one.is_some() == two.is_some()
                    }
                    (one, two) => std::mem::discriminant(one) == std::mem::discriminant(two),
                }
        };
        self.nodes.len() == other.nodes.len() && self.nodes.iter().zip(&other.nodes).all(same)
    }

    fn node(&self, id: i32) -> Option<&Node> {
        let index = match id {
            0 => 0,
            id => usize::try_from(id.checked_sub(self.first)?).ok()? + 1,
        };
        self.nodes.get(index)
    }

    /// Every node's number.
    fn ids(&self) -> impl Iterator<Item = i32> + '_ {
        let first = self.first;
        std::iter::once(0).chain((0..self.nodes.len() as i32 - 1).map(move |index| first + index))
    }

    /// The layout under `id`, `depth` levels deep; all of them for a
    /// negative one.
    fn layout(&self, id: i32, depth: i32, names: &[String]) -> Option<Layout> {
        let node = self.node(id)?;
        let children: &[i32] = if depth == 0 { &[] } else { &node.children };
        let children = children
            .iter()
            .filter_map(|child| self.layout(*child, depth.saturating_sub(1).max(-1), names))
            .map(Value::from)
            .collect();
        Some((id, node.properties(names), children))
    }

    /// The app's id of the item `id`, if it can be chosen.
    fn choice(&self, id: i32) -> Option<u32> {
        match self.node(id)?.kind {
            Kind::Item {
                id, enabled: true, ..
            } => Some(id),
            _ => None,
        }
    }
}

impl Node {
    /// The properties that differ from their defaults, of those in `names`,
    /// or all for no names.
    fn properties(&self, names: &[String]) -> Properties {
        let mut properties = Properties::new();
        let mut set = |name: &str, value: Value<'static>| {
            if names.is_empty() || names.iter().any(|wanted| wanted == name) {
                properties.insert(name.to_owned(), value);
            }
        };
        match &self.kind {
            Kind::Root => set("children-display", "submenu".into()),
            Kind::Separator => set("type", "separator".into()),
            Kind::Submenu { label, enabled } => {
                set("label", label.clone().into());
                set("children-display", "submenu".into());
                set("enabled", (*enabled).into());
            }
            Kind::Item {
                label,
                enabled,
                checked,
                ..
            } => {
                set("label", label.clone().into());
                set("enabled", (*enabled).into());
                if let Some(checked) = checked {
                    set("toggle-type", "checkmark".into());
                    set("toggle-state", i32::from(*checked).into());
                }
            }
        }
        properties
    }
}

/// A label with `&` before its mnemonic letter, as the interface wants it:
/// with `_`, where `__` is an underscore. The bus takes no null character.
fn underscored(label: &str) -> String {
    let mut out = String::with_capacity(label.len());
    let mut characters = label.chars().peekable();
    while let Some(character) = characters.next() {
        match character {
            '&' if characters.peek() == Some(&'&') => {
                characters.next();
                out.push('&');
            }
            '&' if characters.peek().is_some() => out.push('_'),
            '&' | '\0' => {}
            '_' => out.push_str("__"),
            character => out.push(character),
        }
    }
    out
}

/// The object the panel talks to.
pub(super) struct Menu {
    pub(super) tray: TrayId,
    pub(super) tree: Arc<Mutex<Tree>>,
    pub(super) notify: Notify,
}

impl Menu {
    fn tree(&self) -> MutexGuard<'_, Tree> {
        self.tree.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Whether there is a node `id` for the event.
    fn take_event(&self, id: i32, event: &str) -> bool {
        let tree = self.tree();
        let known = tree.node(id).is_some();
        let choice = tree.choice(id).filter(|_| event == "clicked");
        drop(tree);
        if let Some(item) = choice {
            (self.notify)(self.tray, TrayEvent::MenuItem(item));
        }
        known
    }
}

fn unknown(id: i32) -> fdo::Error {
    fdo::Error::InvalidArgs(format!("the menu has no item {id}"))
}

#[zbus::interface(name = "com.canonical.dbusmenu")]
impl Menu {
    fn get_layout(
        &self,
        parent_id: i32,
        recursion_depth: i32,
        property_names: Vec<String>,
    ) -> fdo::Result<(u32, Layout)> {
        let tree = self.tree();
        let layout = tree
            .layout(parent_id, recursion_depth, &property_names)
            .ok_or_else(|| unknown(parent_id))?;
        Ok((tree.revision, layout))
    }

    fn get_group_properties(
        &self,
        ids: Vec<i32>,
        property_names: Vec<String>,
    ) -> Vec<(i32, Properties)> {
        let tree = self.tree();
        let ids = if ids.is_empty() {
            tree.ids().collect()
        } else {
            ids
        };
        ids.into_iter()
            .filter_map(|id| Some((id, tree.node(id)?.properties(&property_names))))
            .collect()
    }

    fn get_property(&self, id: i32, name: String) -> fdo::Result<Value<'static>> {
        let tree = self.tree();
        let node = tree.node(id).ok_or_else(|| unknown(id))?;
        node.properties(std::slice::from_ref(&name))
            .remove(&name)
            .ok_or_else(|| fdo::Error::InvalidArgs(format!("item {id} has the default `{name}`")))
    }

    fn event(&self, id: i32, event_id: &str, _data: Value<'_>, _timestamp: u32) -> fdo::Result<()> {
        if self.take_event(id, event_id) {
            Ok(())
        } else {
            Err(unknown(id))
        }
    }

    /// Returns the ids of `events` that are not in the menu.
    fn event_group(&self, events: Vec<(i32, String, Value<'_>, u32)>) -> Vec<i32> {
        events
            .into_iter()
            .filter(|(id, event, ..)| !self.take_event(*id, event))
            .map(|(id, ..)| id)
            .collect()
    }

    /// Whether the panel must read the layout again before it shows `id`.
    /// Never: it hears of each change when it is made.
    fn about_to_show(&self, id: i32) -> fdo::Result<bool> {
        self.tree()
            .node(id)
            .map(|_| false)
            .ok_or_else(|| unknown(id))
    }

    /// Returns the ids that need a new layout, and those not in the menu.
    fn about_to_show_group(&self, ids: Vec<i32>) -> (Vec<i32>, Vec<i32>) {
        let tree = self.tree();
        let missing = ids.into_iter().filter(|id| tree.node(*id).is_none());
        (Vec::new(), missing.collect())
    }

    #[zbus(property)]
    fn version(&self) -> u32 {
        3
    }

    #[zbus(property)]
    fn text_direction(&self) -> String {
        "ltr".into()
    }

    #[zbus(property)]
    fn status(&self) -> String {
        "normal".into()
    }

    #[zbus(property)]
    fn icon_theme_path(&self) -> Vec<String> {
        Vec::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn item(id: u32, label: &str) -> MenuEntry {
        MenuEntry::Item {
            id,
            label: label.into(),
            accelerator: None,
            enabled: true,
            checked: None,
        }
    }

    #[test]
    fn mnemonics_are_marked_with_an_underscore() {
        assert_eq!(underscored("&File"), "_File");
        assert_eq!(underscored("Save && E&xit"), "Save & E_xit");
        assert_eq!(underscored("snake_case"), "snake__case");
        assert_eq!(underscored("odd&"), "odd");
        assert_eq!(underscored("nu\0ll"), "null");
    }

    #[test]
    fn nodes_keep_their_numbers_only_while_the_menu_has_the_same_items() {
        let submenu = |label: &str| MenuEntry::Submenu {
            label: "More".into(),
            enabled: true,
            entries: vec![item(1, label)],
        };
        let mut tree = Tree::new(&[item(0, "Open"), submenu("One"), item(2, "Quit")]);
        assert_eq!(tree.ids().collect::<Vec<_>>(), [0, 1, 2, 3, 4]);
        assert_eq!(tree.nodes[0].children, [1, 2, 4]);
        assert_eq!(tree.choice(3), Some(1));
        assert_eq!(tree.choice(2), None, "a submenu is not chosen");

        tree.replace(&[item(0, "Show"), submenu("Two"), item(2, "Quit")]);
        assert_eq!(tree.revision(), 2);
        assert_eq!(tree.choice(4), Some(2));

        let mut checked = [item(5, "Show"), submenu("Two"), item(6, "Quit")];
        let MenuEntry::Item { checked: mark, .. } = &mut checked[0] else {
            panic!("an item");
        };
        *mark = Some(false);
        let mut other = Tree::new(&[item(0, "Show"), submenu("Two"), item(2, "Quit")]);
        other.replace(&checked);
        assert_eq!(other.choice(1), None, "it has a check mark now");

        tree.replace(&[item(0, "Delete everything"), item(1, "Quit")]);
        assert_eq!(tree.revision(), 3);
        assert_eq!(tree.choice(1), None, "a late choice finds nothing");
        assert_eq!(tree.nodes[0].children, [6, 7]);
        assert_eq!(tree.choice(6), Some(0));
        assert!(tree.node(-1).is_none() && tree.node(8).is_none());
    }
}
