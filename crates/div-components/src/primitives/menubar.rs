//! Menubar: the headless menubar behind shadcn/ui's `Menubar`, written for
//! Div from the WAI-ARIA Authoring Practices Guide's "Menu and Menubar"
//! pattern on the [`super::menu`] primitive. It is not a port.
//!
//! - The root is a `role="menubar"`. Its triggers are buttons with
//!   `role="menuitem"`, `aria-haspopup="menu"`, `aria-expanded` and
//!   `data-state`, in one tab stop (a roving `tabindex`: the last focused
//!   trigger, the first at the start). ArrowRight and ArrowLeft move focus
//!   between them, wrapping; Home and End go to the first and last.
//! - Each trigger opens its menu like a dropdown's: a press toggles it;
//!   Enter, Space and ArrowDown open it focusing the first item, ArrowUp
//!   the last. In an open menu ArrowRight (on an item that opens no
//!   submenu) and ArrowLeft (outside a submenu) close it and open the
//!   next or previous menu, wrapping, focusing its first item.
//! - Once a menu is open, moving the pointer onto another trigger opens
//!   that trigger's menu instead; a press there then keeps it open (a
//!   second press closes it). A press on another trigger opens its menu.
//! - The menus are not modal: the page keeps its pointer input, and a
//!   press outside closes the menu and focuses what it lands on. Escape
//!   closes the menu and focuses its trigger; Tab closes it and moves on.
//!
//! The styled layer adds `data-slot` and classes. Not built: right-to-left
//! (the arrows swap there), typeahead over the triggers.

use std::cell::RefCell;
use std::rc::Rc;

use div::prelude::{current_document, Element, WeakElement};

use super::collection::sort_in_tree_order;
use super::keys::Key;
use super::menu::{MenuOptions, MenuState};
use super::roving_focus::{listen, same, set_attribute};

struct Entry {
    menu: MenuState,
    trigger: WeakElement,
}

struct Bar {
    entries: RefCell<Vec<Entry>>,
    /// The menu the pointer opened by moving onto its trigger, until it
    /// leaves the trigger: a press there keeps the menu open.
    hover_opened: RefCell<Option<MenuState>>,
}

/// The state of one menubar, shared by its parts. Clones share it.
#[derive(Clone)]
pub struct MenubarState {
    bar: Rc<Bar>,
}

impl Default for MenubarState {
    fn default() -> Self {
        Self::new()
    }
}

impl MenubarState {
    /// Create state for a menu bar with no open menu.
    pub fn new() -> Self {
        Self {
            bar: Rc::new(Bar {
                entries: RefCell::new(Vec::new()),
                hover_opened: RefCell::new(None),
            }),
        }
    }

    /// The `role="menubar"` element holding the triggers.
    pub fn root(&self) -> Element {
        let root = create("div");
        set_attribute(&root, "role", "menubar");
        root
    }

    /// A menu of the menubar: build its trigger with [`Self::trigger`],
    /// its content, items and submenus as a dropdown menu's.
    pub fn menu(&self, options: MenuOptions) -> MenuState {
        let menu = MenuState::with_parent("MenubarMenu", options, None);
        menu.set_modal(false);
        // The bar keeps its menus, so a menu must not keep the bar.
        let bar = Rc::downgrade(&self.bar);
        menu.on_across(move |own, right| {
            if let Some(bar) = bar.upgrade() {
                MenubarState { bar }.move_across(own, right);
            }
        });
        menu
    }

    /// The trigger of `menu`, which [`Self::menu`] made.
    pub fn trigger(&self, menu: &MenuState) -> Element {
        let trigger = create("button");
        set_attribute(&trigger, "type", "button");
        // Before the menu's own press listener: another open menu closes
        // without taking focus back, so this one's opening keeps it.
        let (bar, own) = (self.clone(), menu.clone());
        listen(&trigger, "pointerdown", move |event| {
            let hovered = bar.bar.hover_opened.borrow_mut().take();
            if hovered.is_some_and(|menu| menu.same_as(&own)) && own.is_open() {
                // The pointer opened it on the way: the press does not
                // toggle it shut, nor move focus.
                event.prevent_default();
                event.stop_immediate_propagation();
                return;
            }
            bar.close_others(&own);
        });
        menu.attach_trigger(&trigger);
        set_attribute(&trigger, "role", "menuitem");
        let first = self.bar.entries.borrow().is_empty();
        set_attribute(&trigger, "tabindex", if first { "0" } else { "-1" });
        self.bar.entries.borrow_mut().push(Entry {
            menu: menu.clone(),
            trigger: trigger.downgrade(),
        });
        let (bar, weak) = (self.clone(), trigger.downgrade());
        listen(&trigger, "focus", move |_| {
            if let Some(trigger) = weak.upgrade() {
                bar.make_tab_stop(&trigger);
            }
        });
        let (bar, weak) = (self.clone(), trigger.downgrade());
        listen(&trigger, "keydown", move |event| {
            let Some(trigger) = weak.upgrade() else {
                return;
            };
            let triggers = bar.triggers();
            let Some(at) = triggers.iter().position(|known| same(known, &trigger)) else {
                return;
            };
            let last = triggers.len() - 1;
            let next = match Key::of(event) {
                Some(Key::ArrowRight) => (at + 1) % triggers.len(),
                Some(Key::ArrowLeft) => (at + last) % triggers.len(),
                Some(Key::Home) => 0,
                Some(Key::End) => last,
                _ => return,
            };
            event.prevent_default();
            let _ = triggers[next].focus();
        });
        let (bar, own) = (self.clone(), menu.clone());
        let hover = move || {
            let another_open = bar.open_menus().iter().any(|menu| !menu.same_as(&own));
            if another_open && !own.is_open() {
                bar.close_others(&own);
                if let Some(trigger) = bar.trigger_of(&own) {
                    bar.make_tab_stop(&trigger);
                }
                own.open_from_pointer();
                *bar.bar.hover_opened.borrow_mut() = Some(own.clone());
            }
        };
        let hover = Rc::new(hover);
        for event in ["pointerenter", "pointermove"] {
            let hover = hover.clone();
            listen(&trigger, event, move |_| hover());
        }
        let bar = self.clone();
        listen(&trigger, "pointerleave", move |_| {
            bar.bar.hover_opened.borrow_mut().take();
        });
        trigger
    }

    fn entries_in_order(&self) -> Vec<(MenuState, Element)> {
        let mut entries: Vec<(MenuState, Element)> = self
            .bar
            .entries
            .borrow()
            .iter()
            .filter_map(|entry| Some((entry.menu.clone(), entry.trigger.upgrade()?)))
            .collect();
        sort_in_tree_order(&mut entries, |(_, trigger)| trigger.clone());
        entries
    }

    fn triggers(&self) -> Vec<Element> {
        self.entries_in_order()
            .into_iter()
            .map(|(_, trigger)| trigger)
            .collect()
    }

    fn trigger_of(&self, menu: &MenuState) -> Option<Element> {
        self.entries_in_order()
            .into_iter()
            .find(|(known, _)| known.same_as(menu))
            .map(|(_, trigger)| trigger)
    }

    fn open_menus(&self) -> Vec<MenuState> {
        self.bar
            .entries
            .borrow()
            .iter()
            .filter(|entry| entry.menu.is_still_open())
            .map(|entry| entry.menu.clone())
            .collect()
    }

    fn close_others(&self, keep: &MenuState) {
        for menu in self.open_menus() {
            if !menu.same_as(keep) {
                menu.close_without_focus();
            }
        }
    }

    fn make_tab_stop(&self, trigger: &Element) {
        for other in self.triggers() {
            let index = if same(&other, trigger) { "0" } else { "-1" };
            set_attribute(&other, "tabindex", index);
        }
    }

    /// ArrowRight or ArrowLeft left `menu` sideways: open the next or
    /// previous menu.
    fn move_across(&self, menu: &MenuState, right: bool) {
        let entries = self.entries_in_order();
        let Some(at) = entries.iter().position(|(known, _)| known.same_as(menu)) else {
            return;
        };
        let count = entries.len();
        let next = if right {
            (at + 1) % count
        } else {
            (at + count - 1) % count
        };
        let (next_menu, next_trigger) = entries[next].clone();
        if next_menu.same_as(menu) {
            return;
        }
        menu.close_without_focus();
        self.make_tab_stop(&next_trigger);
        next_menu.open_from_keyboard(true);
    }
}

fn create(tag: &str) -> Element {
    Element::create(&current_document(), tag).expect("create an element")
}

#[cfg(test)]
mod tests {
    use div::prelude::{with_document, Document};
    use div::MouseEventType;

    use super::*;
    use crate::primitives::popover::tests::Driver;

    struct Page {
        driver: Driver,
        bar: Element,
        menus: Vec<MenuState>,
        triggers: Vec<Element>,
        /// Each menu's items; File's third item opens the Share submenu.
        items: Vec<Vec<Element>>,
        share: MenuState,
        share_items: Vec<Element>,
        field: Element,
    }

    fn page() -> Page {
        let document = Document::new(800, 600).unwrap();
        let built = with_document(&document, || {
            let state = MenubarState::new();
            let bar = state.root();
            bar.set_attribute("style", "display: flex; gap: 4px; margin: 20px")
                .unwrap();
            let mut menus = Vec::new();
            let mut triggers = Vec::new();
            let mut items = Vec::new();
            let mut share = None;
            let mut share_items = Vec::new();
            for (name, entries) in [
                ("File", vec!["New Tab", "New Window", "Share", "Print"]),
                ("Edit", vec!["Undo", "Redo"]),
                ("View", vec!["Reload", "Full Screen"]),
            ] {
                let menu = state.menu(MenuOptions::default());
                let trigger = state.trigger(&menu);
                trigger.set_text(name).unwrap();
                let content = menu.content();
                let mut own = Vec::new();
                for entry in entries {
                    let item = if entry == "Share" {
                        let sub = menu.sub(MenuOptions::default());
                        let item = sub.sub_trigger(false);
                        let sub_content = sub.content();
                        for text in ["Email", "Messages"] {
                            let sub_item = sub.item(false, None);
                            sub_item.set_text(text).unwrap();
                            sub_item
                                .set_attribute("style", "width: 100px; height: 24px")
                                .unwrap();
                            sub_content.append_child(&sub_item).unwrap();
                            share_items.push(sub_item);
                        }
                        // The submenu's popup holds its content.
                        let _ = sub_content;
                        share = Some(sub);
                        item
                    } else {
                        menu.item(false, None)
                    };
                    item.set_text(entry).unwrap();
                    item.set_attribute("style", "width: 120px; height: 24px")
                        .unwrap();
                    content.append_child(&item).unwrap();
                    own.push(item);
                }
                bar.append_child(&trigger).unwrap();
                menus.push(menu);
                triggers.push(trigger);
                items.push(own);
            }
            let field = Element::create(&document, "input").unwrap();
            field.set_attribute("style", "margin-top: 300px").unwrap();
            document.body().append_child(&bar).unwrap();
            document.body().append_child(&field).unwrap();
            (
                bar,
                menus,
                triggers,
                items,
                share.unwrap(),
                share_items,
                field,
            )
        });
        let (bar, menus, triggers, items, share, share_items, field) = built;
        let mut driver = Driver::new(document);
        driver.frames(32.0);
        Page {
            driver,
            bar,
            menus,
            triggers,
            items,
            share,
            share_items,
            field,
        }
    }

    fn focused_is(page: &Page, element: &Element) -> bool {
        page.driver
            .focused()
            .is_some_and(|focused| focused.is_same_node(element).unwrap())
    }

    fn open(page: &Page) -> Vec<bool> {
        page.menus.iter().map(MenuState::is_open).collect()
    }

    fn attr(element: &Element, name: &str) -> Option<String> {
        element.get_attribute(name).unwrap()
    }

    #[test]
    fn the_triggers_are_menuitems_in_one_tab_stop() {
        let page = page();
        assert_eq!(attr(&page.bar, "role").as_deref(), Some("menubar"));
        for (index, trigger) in page.triggers.iter().enumerate() {
            assert_eq!(attr(trigger, "role").as_deref(), Some("menuitem"));
            assert_eq!(attr(trigger, "aria-haspopup").as_deref(), Some("menu"));
            assert_eq!(attr(trigger, "aria-expanded").as_deref(), Some("false"));
            let expected = if index == 0 { "0" } else { "-1" };
            assert_eq!(attr(trigger, "tabindex").as_deref(), Some(expected));
        }
        page.triggers[0].focus().unwrap();
        page.driver.press(Key::ArrowRight);
        assert!(focused_is(&page, &page.triggers[1]));
        assert_eq!(attr(&page.triggers[1], "tabindex").as_deref(), Some("0"));
        assert_eq!(attr(&page.triggers[0], "tabindex").as_deref(), Some("-1"));
        page.driver.press(Key::End);
        assert!(focused_is(&page, &page.triggers[2]));
        page.driver.press(Key::ArrowRight);
        assert!(focused_is(&page, &page.triggers[0]), "wraps");
        page.driver.press(Key::ArrowLeft);
        assert!(focused_is(&page, &page.triggers[2]), "wraps back");
        page.driver.press(Key::Home);
        assert!(focused_is(&page, &page.triggers[0]));
        assert_eq!(open(&page), [false, false, false], "moving opens nothing");
    }

    #[test]
    fn the_arrows_move_between_open_menus() {
        let page = page();
        page.triggers[0].focus().unwrap();
        page.driver.press(Key::ArrowDown);
        assert_eq!(open(&page), [true, false, false]);
        assert!(focused_is(&page, &page.items[0][0]), "the first item");
        page.driver.press(Key::ArrowRight);
        assert_eq!(open(&page), [false, true, false]);
        assert!(focused_is(&page, &page.items[1][0]));
        assert_eq!(attr(&page.triggers[1], "tabindex").as_deref(), Some("0"));
        page.driver.press(Key::ArrowLeft);
        page.driver.press(Key::ArrowLeft);
        assert_eq!(open(&page), [false, false, true], "wraps to the last menu");
        assert!(focused_is(&page, &page.items[2][0]));
        page.driver.press(Key::Escape);
        assert_eq!(open(&page), [false, false, false]);
        assert!(
            focused_is(&page, &page.triggers[2]),
            "focus returns to its trigger"
        );
    }

    #[test]
    fn a_submenu_takes_arrow_right_and_its_items_pass_it_on() {
        let page = page();
        page.triggers[0].focus().unwrap();
        page.driver.press(Key::Enter);
        page.driver.press(Key::ArrowDown);
        page.driver.press(Key::ArrowDown);
        assert!(focused_is(&page, &page.items[0][2]), "on Share");
        page.driver.press(Key::ArrowRight);
        assert!(page.share.is_open(), "ArrowRight opens the submenu");
        assert_eq!(open(&page), [true, false, false]);
        assert!(focused_is(&page, &page.share_items[0]));
        page.driver.press(Key::ArrowLeft);
        assert!(!page.share.is_open(), "ArrowLeft closes only the submenu");
        assert_eq!(open(&page), [true, false, false]);
        assert!(focused_is(&page, &page.items[0][2]));
        page.driver.press(Key::ArrowRight);
        page.driver.press(Key::ArrowRight);
        assert_eq!(
            open(&page),
            [false, true, false],
            "ArrowRight on an item without a submenu opens the next menu"
        );
        assert!(!page.share.is_open());
        assert!(focused_is(&page, &page.items[1][0]));
    }

    #[test]
    fn once_one_is_open_the_pointer_switches_menus() {
        let page = page();
        page.driver.hover(&page.triggers[1]);
        assert_eq!(
            open(&page),
            [false, false, false],
            "hovering alone opens nothing"
        );
        page.driver.click(&page.triggers[0]);
        assert_eq!(open(&page), [true, false, false]);
        page.driver.hover(&page.triggers[1]);
        assert_eq!(
            open(&page),
            [false, true, false],
            "hovering a neighbour opens it"
        );
        assert!(
            page.driver
                .focused()
                .is_some_and(|focused| !focused.is_same_node(&page.triggers[0]).unwrap()),
            "the closed menu does not take focus back"
        );
        page.driver.click(&page.triggers[2]);
        assert_eq!(
            open(&page),
            [false, false, true],
            "the hover opened it on the way; the press keeps it"
        );
        page.driver.click(&page.triggers[2]);
        assert_eq!(
            open(&page),
            [false, false, false],
            "a second press closes it"
        );
    }

    #[test]
    fn a_press_outside_closes_and_lands_where_it_was_made() {
        let page = page();
        page.driver.click(&page.triggers[1]);
        assert_eq!(open(&page), [false, true, false]);
        let rect = page.field.bounding_rect().unwrap().unwrap();
        page.driver.mouse(
            &[
                MouseEventType::Move,
                MouseEventType::Down,
                MouseEventType::Up,
            ],
            rect.x + 5.0,
            rect.y + rect.height / 2.0,
        );
        assert_eq!(open(&page), [false, false, false]);
        assert!(
            focused_is(&page, &page.field),
            "not modal: the press focuses the field"
        );
    }
}
