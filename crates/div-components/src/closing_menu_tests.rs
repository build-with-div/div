//! A menu that is closing takes nothing more from the pointer: not while it
//! fades, and not from the item the pointer leaves.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use div::prelude::*;
use div::MouseEventType::{Down, Move, Up};

use crate::primitives::combobox::{ComboboxOptions, ComboboxState};
use crate::primitives::popover::tests::Driver;
use crate::primitives::Key;
use crate::test_support::{page, slot};
use crate::*;

struct Page {
    driver: Driver,
    /// What the items ran, one digit each: 1 for "Rename", 2 for
    /// "Duplicate", 3 for "Mail" in the submenu.
    ran: Rc<Cell<u32>>,
}

/// A field and a dropdown menu. Its first item shows the field and focuses
/// it.
fn menu_page() -> Page {
    let ran = Rc::new(Cell::new(0));
    let count = ran.clone();
    let document = page(800, 600, move || {
        let run = move |digit: u32| {
            let count = count.clone();
            move || count.set(count.get() * 10 + digit)
        };
        let first = run(1);
        let rename = move || {
            first();
            let field = slot(&current_document().body(), "field").unwrap();
            field.set_attribute("style", "").unwrap();
            field.focus().unwrap();
        };
        view! {
            <div style="padding: 100px 250px">
                <input data-slot="field" style="display: none" />
                <DropdownMenu>
                    <DropdownMenuTrigger>"Open"</DropdownMenuTrigger>
                    <DropdownMenuContent>
                        <DropdownMenuItem on_select={rename}>"Rename"</DropdownMenuItem>
                        <DropdownMenuItem on_select={run(2)}>"Duplicate"</DropdownMenuItem>
                        <DropdownMenuCheckboxItem>"Pinned"</DropdownMenuCheckboxItem>
                        <DropdownMenuSub>
                            <DropdownMenuSubTrigger>"Share"</DropdownMenuSubTrigger>
                            <DropdownMenuSubContent>
                                <DropdownMenuItem on_select={run(3)}>"Mail"</DropdownMenuItem>
                            </DropdownMenuSubContent>
                        </DropdownMenuSub>
                    </DropdownMenuContent>
                </DropdownMenu>
            </div>
        }
    });
    let mut driver = Driver::new(document);
    driver.frames(32.0);
    Page { driver, ran }
}

impl Page {
    fn part(&self, name: &str) -> Element {
        self.found(name).unwrap_or_else(|| panic!("no {name}"))
    }

    fn found(&self, name: &str) -> Option<Element> {
        slot(&self.driver.document.body(), name)
    }

    fn open(&mut self) {
        self.driver.click(&self.part("dropdown-menu-trigger"));
        self.driver.frames(500.0);
    }

    fn item(&self, text: &str) -> Element {
        fn find(root: &Element, text: &str) -> Option<Element> {
            let is_item = root
                .get_attribute("role")
                .unwrap()
                .is_some_and(|role| role.starts_with("menuitem"));
            if is_item && root.text_content().unwrap().trim() == text {
                return Some(root.clone());
            }
            let mut child = root.first_child().unwrap();
            while let Some(node) = child {
                if let Some(found) = find(&node, text) {
                    return Some(found);
                }
                child = node.next_sibling().unwrap();
            }
            None
        }
        find(&self.driver.document.body(), text).unwrap_or_else(|| panic!("no item {text}"))
    }

    fn centre(&self, text: &str) -> (f32, f32) {
        let rect = self.item(text).bounding_rect().unwrap().unwrap();
        (rect.x + rect.width / 2.0, rect.y + rect.height / 2.0)
    }
}

#[test]
fn the_pointer_leaves_the_focus_where_the_item_put_it() {
    let mut page = menu_page();
    page.open();
    let (x, y) = page.centre("Rename");
    page.driver.mouse(&[Move, Down, Up], x, y);
    let field = page.part("field");
    assert!(field.has_focus().unwrap());
    assert!(
        page.found("dropdown-menu-content").is_some(),
        "still fading"
    );
    // Over the item, over another one, and away.
    let (other_x, other_y) = page.centre("Duplicate");
    for (x, y) in [(x + 1.0, y), (other_x, other_y), (5.0, 5.0)] {
        page.driver.mouse(&[Move], x, y);
        assert!(field.has_focus().unwrap(), "a move to {x}, {y}");
        page.driver.frames(16.0);
    }
    page.driver.frames(500.0);
    assert!(page.found("dropdown-menu-content").is_none());
    assert!(field.has_focus().unwrap());
    assert_eq!(page.ran.get(), 1);
}

#[test]
fn a_double_click_runs_the_item_once() {
    let mut page = menu_page();
    page.open();
    let (x, y) = page.centre("Duplicate");
    page.driver.mouse(&[Move, Down, Up, Down, Up], x, y);
    assert_eq!(page.ran.get(), 2, "ran once");
    page.driver.frames(500.0);

    page.open();
    let (x, y) = page.centre("Pinned");
    page.driver.mouse(&[Move, Down, Up, Down, Up], x, y);
    let checked = page.item("Pinned").get_attribute("aria-checked").unwrap();
    assert_eq!(checked.as_deref(), Some("true"), "toggled once");
    page.driver.frames(500.0);

    page.open();
    page.driver.click(&page.item("Share"));
    page.driver.frames(500.0);
    let (x, y) = page.centre("Mail");
    page.driver.mouse(&[Move, Down, Up, Down, Up], x, y);
    assert_eq!(page.ran.get(), 23, "ran once in the submenu");
}

/// The same in a combobox, where choosing the value again would clear it.
#[test]
fn a_double_click_chooses_a_combobox_value_once() {
    let changes = Rc::new(RefCell::new(Vec::new()));
    let seen = changes.clone();
    let document = page(800, 600, move || {
        let state = ComboboxState::new(ComboboxOptions {
            on_value_change: Some(Rc::new(move |value: String| seen.borrow_mut().push(value))),
            ..ComboboxOptions::default()
        });
        view! {
            <Combobox state={state}>
                <ComboboxTrigger placeholder={"Framework"} />
                <ComboboxContent>
                    <Command>
                        <CommandInput placeholder={"Search"} />
                        <CommandList>
                            <ComboboxItem value={"remix"} label={"Remix"} />
                            <ComboboxItem value={"astro"} label={"Astro"} />
                        </CommandList>
                    </Command>
                </ComboboxContent>
            </Combobox>
        }
    });
    let mut driver = Driver::new(document);
    let find = |name: &str| slot(&driver.document.body(), name).expect(name);
    let (trigger, item) = (find("popover-trigger"), find("command-item"));
    driver.click(&trigger);
    driver.frames(500.0);
    let rect = item.bounding_rect().unwrap().expect("a box");
    let (x, y) = (rect.x + rect.width / 2.0, rect.y + rect.height / 2.0);
    driver.mouse(&[Move, Down, Up, Down, Up], x, y);
    assert_eq!(*changes.borrow(), ["remix"]);
}

/// Opened again while it still fades, or later, the menu and its submenu
/// take the pointer again.
#[test]
fn a_menu_opened_again_takes_the_pointer() {
    let mut page = menu_page();
    for wait in [0.0, 500.0] {
        page.open();
        // A submenu closed from the keyboard fades too.
        page.driver.click(&page.item("Share"));
        page.driver.frames(500.0);
        page.item("Mail").focus().unwrap();
        page.driver.press(Key::ArrowLeft);
        page.driver.frames(wait);
        page.driver.click(&page.item("Share"));
        page.driver.frames(500.0);
        page.ran.set(0);
        page.driver.click(&page.item("Mail"));
        assert_eq!(page.ran.get(), 3, "after {wait} ms");
        page.driver.frames(wait);
    }
}
