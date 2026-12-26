//! A select in a list that is pinned to the viewport, by `position: fixed`
//! or `sticky`, on a scrolled page: its list opens beside its trigger, the
//! page and the pinned list stay where they are, and the focused option
//! shows.

use div::prelude::*;
use div::{KeyEventType, Modifiers, MouseButton, MouseEventType, Rect};
use div_components::primitives::{Key, MenuOptions, MenuState, SelectOptions, SelectState};
use div_components::*;

const PINNED: &[(&str, &str)] = &[
    ("fixed", "position: fixed; left: 20px; top: 40px"),
    ("fixed bottom", "position: fixed; left: 20px; bottom: 20px"),
    ("sticky", "position: sticky; top: 40px"),
    ("sticky bottom", "position: sticky; bottom: 20px"),
    (
        "fixed, transformed",
        "position: fixed; left: 20px; top: 40px; transform: translateX(10px)",
    ),
    ("in the page", "margin-top: 560px"),
];

/// Built inside the select, whose state they need.
fn options() -> Vec<ViewNode> {
    (0..24)
        .map(|n| {
            view! { <SelectItem value={format!("{n}")}>{format!("Option {n}")}</SelectItem> }
        })
        .collect()
}

struct Page {
    document: Document,
    list: Element,
    trigger: Element,
}

fn page(pinned: &str, position: SelectPosition, chosen: Option<&str>) -> Page {
    let document = Document::new(800, 600).unwrap();
    document.set_style_preset(PRESET).unwrap();
    let chosen = chosen.map(str::to_owned);
    with_document(&document, || {
        create_scope(|| {
            let rows: Vec<ViewNode> = (0..16)
                .map(|row| {
                    let select = (row == 8).then(|| {
                        view! {
                            <Select state={SelectState::new(SelectOptions { default_value: chosen.clone(), ..SelectOptions::default() })}>
                                <SelectTrigger width={"160px"}><SelectValue placeholder={"Pick"} /></SelectTrigger>
                                <SelectContent position={position}>{options()}</SelectContent>
                            </Select>
                        }
                    });
                    view! { <div style="height: 40px">{select.unwrap_or(ViewNode::Empty)}</div> }
                })
                .collect();
            let style = format!("{pinned}; width: 240px; height: 300px; overflow-y: auto");
            // A list that sticks to the bottom comes after what is on screen.
            let before = if pinned.contains("bottom") { 1500 } else { 0 };
            let view = view! {
                <div style="height: 3000px">
                    <div style={format!("height: {before}px")}></div>
                    <div id="list" style={style}>{rows}</div>
                </div>
            };
            mount_view(&document.body(), view);
        });
    });
    document.update_all().unwrap();
    let list = document.element_by_id("list").unwrap().unwrap();
    document.document_element().scroll_to(0.0, 500.0).unwrap();
    list.scroll_to(0.0, 170.0).unwrap();
    settle(&document);
    let trigger = by_role(&document.body(), "combobox").unwrap();
    Page {
        document,
        list,
        trigger,
    }
}

fn settle(document: &Document) {
    document.update_all().unwrap();
    let start = document.get_time().unwrap();
    for frame in [16.0, 400.0] {
        document.begin_frame(start + frame).unwrap();
    }
}

fn by_role(root: &Element, role: &str) -> Option<Element> {
    if root.get_attribute("role").unwrap().as_deref() == Some(role) {
        return Some(root.clone());
    }
    let mut child = root.first_child().unwrap();
    while let Some(node) = child {
        if let Some(found) = by_role(&node, role) {
            return Some(found);
        }
        child = node.next_sibling().unwrap();
    }
    None
}

fn rect(element: &Element) -> Rect {
    element.bounding_rect().unwrap().unwrap()
}

fn inside(inner: Rect, outer: Rect) -> bool {
    inner.y >= outer.y && inner.y + inner.height <= outer.y + outer.height
}

impl Page {
    fn mouse(&self, x: f32, y: f32) {
        for kind in [
            MouseEventType::Move,
            MouseEventType::Down,
            MouseEventType::Up,
        ] {
            self.document
                .dispatch_mouse_event(kind, x, y, MouseButton::Main, Modifiers::NONE)
                .unwrap();
        }
        settle(&self.document);
    }

    fn press(&self, key: Key) {
        self.key(key);
        settle(&self.document);
    }

    fn key(&self, key: Key) {
        for kind in [KeyEventType::Down, KeyEventType::Up] {
            self.document
                .dispatch_key_input(kind, key.code(), key.text(), None, Modifiers::NONE)
                .unwrap();
        }
    }

    fn scrolls(&self) -> (f64, f64) {
        (
            self.document.document_element().scroll_top().unwrap(),
            self.list.scroll_top().unwrap(),
        )
    }

    /// What is wrong with the open list now.
    fn faults(&self, position: SelectPosition, when: &str) -> Vec<String> {
        let mut faults = Vec::new();
        let Some(content) = by_role(&self.document.body(), "listbox") else {
            return vec![format!("{when}: no list")];
        };
        let (content, trigger) = (rect(&content), rect(&self.trigger));
        let viewport = Rect {
            x: 0.0,
            y: 0.0,
            width: 800.0,
            height: 600.0,
        };
        if !inside(content, viewport) {
            faults.push(format!("{when}: outside the viewport: {content:?}"));
        }
        let beside = (content.y - (trigger.y + trigger.height + 4.0)).abs() <= 0.5
            || (content.y + content.height + 4.0 - trigger.y).abs() <= 0.5;
        let over = position == SelectPosition::ItemAligned
            && content.y <= trigger.y
            && content.y + content.height >= trigger.y + trigger.height;
        if !(beside || over) {
            faults.push(format!("{when}: {content:?} is not at {trigger:?}"));
        }
        let focused = self.document.focused_element().unwrap().unwrap();
        if !inside(rect(&focused), content) {
            faults.push(format!(
                "{when}: {:?} at {:?} does not show in {content:?}",
                focused.text_content().unwrap(),
                rect(&focused)
            ));
        }
        faults
    }
}

#[test]
fn a_select_in_a_pinned_list_opens_at_its_trigger_and_scrolls_only_its_own_list() {
    let mut faults = Vec::new();
    for (name, pinned) in PINNED {
        for (position, chosen) in [
            (SelectPosition::Popper, None),
            (SelectPosition::ItemAligned, Some("20")),
        ] {
            let page = page(pinned, position, chosen);
            let before = page.scrolls();
            let trigger = rect(&page.trigger);
            let case = format!("{name}, {position:?}, {chosen:?}");
            if trigger.y < 0.0 || trigger.y > 560.0 {
                faults.push(format!("{case}: the trigger doesn't show: {trigger:?}"));
                continue;
            }
            page.mouse(trigger.x + 20.0, trigger.y + 10.0);
            let mut found = page.faults(position, "opened");
            for _ in 0..12 {
                page.key(Key::ArrowDown);
            }
            settle(&page.document);
            found.extend(page.faults(position, "after ArrowDown"));
            page.press(Key::End);
            found.extend(page.faults(position, "after End"));
            page.press(Key::Home);
            found.extend(page.faults(position, "after Home"));
            if page.scrolls() != before {
                found.push(format!("scrolled: {:?} from {before:?}", page.scrolls()));
            }
            page.press(Key::Enter);
            if by_role(&page.document.body(), "listbox").is_some() {
                found.push("Enter leaves it open".to_owned());
            }
            if page.scrolls() != before {
                found.push(format!(
                    "scrolled on closing: {:?} from {before:?}",
                    page.scrolls()
                ));
            }
            faults.extend(found.into_iter().map(|fault| format!("{case}: {fault}")));
        }
    }
    assert!(
        faults.is_empty(),
        "{}:\n{}",
        faults.len(),
        faults.join("\n")
    );
}

/// `focus()` scrolls (HTML, "focus(options)"): a key in a menu longer than
/// the window shows the item it reaches.
#[test]
fn keys_in_a_long_menu_show_the_item() {
    let document = Document::new(400, 200).unwrap();
    document.set_style_preset(PRESET).unwrap();
    with_document(&document, || {
        create_scope(|| {
            let items = || -> Vec<ViewNode> {
                (0..20)
                    .map(|n| view! { <DropdownMenuItem>{format!("Item {n}")}</DropdownMenuItem> })
                    .collect()
            };
            let view = view! {
                <DropdownMenu state={MenuState::new(MenuOptions::default())}>
                    <DropdownMenuTrigger>"Open"</DropdownMenuTrigger>
                    <DropdownMenuContent>{items()}</DropdownMenuContent>
                </DropdownMenu>
            };
            mount_view(&document.body(), view);
        });
    });
    settle(&document);
    let trigger = document.body().first_child().unwrap().unwrap();
    trigger.focus().unwrap();
    let press = |key: Key| {
        for kind in [KeyEventType::Down, KeyEventType::Up] {
            document
                .dispatch_key_input(kind, key.code(), key.text(), None, Modifiers::NONE)
                .unwrap();
        }
        settle(&document);
    };
    press(Key::ArrowDown);
    let menu = by_role(&document.body(), "menu").expect("the menu is open");
    for (key, name) in [
        (Key::End, "Item 19"),
        (Key::Home, "Item 0"),
        (Key::ArrowUp, "Item 19"),
        (Key::ArrowDown, "Item 0"),
    ] {
        press(key);
        let item = document.focused_element().unwrap().expect("an item");
        assert_eq!(item.text_content().unwrap(), name);
        assert!(
            inside(rect(&item), rect(&menu)),
            "{name} at {:?} in {:?}",
            rect(&item),
            rect(&menu)
        );
    }
}
