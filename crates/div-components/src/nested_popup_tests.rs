//! A select, a menu and a tooltip opened from inside a popover or a hover
//! card: they show above it, take the pointer, and leave it open.

use std::cell::Cell;
use std::rc::Rc;

use div::prelude::*;
use div::MouseEventType::{Down, Move, Up};

use crate::primitives::popover::tests::Driver;
use crate::primitives::popover::{PopoverOptions, PopoverState};
use crate::primitives::select::{SelectOptions, SelectState};
use crate::primitives::{DialogOptions, DialogState, Key};
use crate::test_support::{page, slot};
use crate::*;

div::stylesheet!(stack {
    .nested-popup-stack > :not(:last-child) {
        margin-bottom: 40px;
        border-bottom: 3px solid black;
        padding-bottom: 5px;
    }
    .nested-popup-next > * + * { margin-top: 8px }
    .nested-popup-ends > :first-child { padding-top: 11px }
    .nested-popup-ends > :last-child { padding-bottom: 13px }
});

fn driver(build: impl FnOnce() -> ViewNode) -> Driver {
    let mut driver = Driver::new(page(800, 600, build));
    driver.frames(32.0);
    driver
}

fn all(root: &Element, name: &str) -> Vec<Element> {
    let mut found = Vec::new();
    if root.get_attribute("data-slot").unwrap().as_deref() == Some(name) {
        found.push(root.clone());
    }
    let mut child = root.first_child().unwrap();
    while let Some(node) = child {
        found.extend(all(&node, name));
        child = node.next_sibling().unwrap();
    }
    found
}

fn part(driver: &Driver, name: &str) -> Element {
    slot(&driver.document.body(), name).unwrap_or_else(|| panic!("no {name}"))
}

fn centre(element: &Element) -> (f32, f32) {
    let rect = element.bounding_rect().unwrap().expect("a box");
    (rect.x + rect.width / 2.0, rect.y + rect.height / 2.0)
}

/// Whether a press at `element`'s centre lands on it.
fn is_hit(driver: &Driver, element: &Element) -> bool {
    let (x, y) = centre(element);
    let hit = driver.document.hit_test(x, y).unwrap();
    hit.is_some_and(|hit| element.contains(&hit).unwrap())
}

fn open_popover(driver: &mut Driver) -> Element {
    driver.click(&part(driver, "popover-trigger"));
    driver.frames(500.0);
    let content = part(driver, "popover-content");
    assert!(content.is_popover_open().unwrap());
    content
}

fn page_takes_the_pointer(driver: &Driver) -> bool {
    let style = driver.document.body().computed_style().unwrap();
    style.pointer_events != div::typed_style::PointerEvents::None
}

fn sizes(state: &SelectState) -> ViewNode {
    let state = state.clone();
    view! {
        <Select state={state}>
            <SelectTrigger width={"180px"}>
                <SelectValue placeholder={"Size"} />
            </SelectTrigger>
            <SelectContent>
                <SelectItem value={"s"}>"Small"</SelectItem>
                <SelectItem value={"m"}>"Medium"</SelectItem>
                <SelectItem value={"l"}>"Large"</SelectItem>
            </SelectContent>
        </Select>
    }
}

/// A popover holding a select, a button and the page's own button beside it.
fn select_in_a_popover(popover: PopoverOptions) -> (Driver, SelectState, PopoverState) {
    let kept = Rc::new(std::cell::RefCell::new(None));
    let keep = kept.clone();
    let driver = driver(move || {
        let select = SelectState::new(SelectOptions::default());
        let state = PopoverState::new(popover);
        *keep.borrow_mut() = Some((select.clone(), state.clone()));
        view! {
            <div style="padding: 100px 250px">
                <Popover state={state}>
                    <PopoverTrigger>"Filter"</PopoverTrigger>
                    <PopoverContent>
                        {sizes(&select)}
                        <p>"Applies to every result"</p>
                    </PopoverContent>
                </Popover>
            </div>
        }
    });
    let (select, state) = kept.borrow_mut().take().unwrap();
    (driver, select, state)
}

#[test]
fn a_select_in_a_popover_shows_above_it_and_a_choice_leaves_it_open() {
    let (mut driver, select, popover) = select_in_a_popover(PopoverOptions::default());
    let content = open_popover(&mut driver);
    let trigger = part(&driver, "select-trigger");
    driver.click(&trigger);
    driver.frames(500.0);
    assert!(select.is_open());
    let items = all(&driver.document.body(), "select-item");
    assert_eq!(items.len(), 3);
    for item in &items {
        assert!(is_hit(&driver, item), "{:?}", item.text_content());
    }
    let (x, y) = centre(&items[1]);
    driver.mouse(&[Move, Down], x, y);
    assert!(popover.is_open(), "the press is inside the popover");
    driver.mouse(&[Up], x, y);
    assert_eq!(select.value().as_deref(), Some("m"));
    assert!(!select.is_open());
    driver.frames(500.0);
    assert!(popover.is_open());
    assert!(content.is_popover_open().unwrap());
    assert!(slot(&driver.document.body(), "select-content").is_none());
    assert!(trigger.has_focus().unwrap());
    // Escape is the list's first and the popover's next.
    driver.press(Key::Enter);
    assert!(select.is_open());
    driver.press(Key::Escape);
    assert!(!select.is_open() && popover.is_open());
    driver.press(Key::Escape);
    assert!(!popover.is_open());
}

/// Radix's layers: while a select or menu takes the page's pointer input, a
/// press outside it closes it alone, on the popover's card as beside it.
#[test]
fn a_press_outside_the_list_closes_the_list_alone() {
    let (mut driver, select, popover) = select_in_a_popover(PopoverOptions::default());
    let content = open_popover(&mut driver);
    let card = content.bounding_rect().unwrap().unwrap();
    let on_card = (card.x + card.width - 4.0, card.y + card.height - 4.0);
    for (x, y) in [on_card, (5.0, 595.0)] {
        driver.click(&part(&driver, "select-trigger"));
        driver.frames(500.0);
        assert!(select.is_open());
        driver.mouse(&[Move, Down, Up], x, y);
        assert!(!select.is_open(), "closed by a press at {x}, {y}");
        assert!(popover.is_open(), "not closed by a press at {x}, {y}");
        driver.frames(500.0);
    }
    driver.mouse(&[Move, Down, Up], 5.0, 595.0);
    assert!(!popover.is_open(), "the next press closes the popover");
}

/// An open list or tooltip is no sibling the card's own layout sees: classes
/// such as `space-y-2` and `divide-y` style every child but the last.
#[test]
fn an_open_list_leaves_the_card_as_it_was() {
    let (mut driver, select, _popover) = select_in_a_popover(PopoverOptions::default());
    driver.document.adopt_stylesheet(&stack::SHEET).unwrap();
    let content = part(&driver, "popover-content");
    content
        .add_class(stack::classes::nested_popup_stack.as_ref())
        .unwrap();
    open_popover(&mut driver);
    let card = content.bounding_rect().unwrap().unwrap();
    let trigger = part(&driver, "select-trigger");
    driver.press(Key::Tab);
    trigger.focus().unwrap();
    driver.press(Key::Enter);
    driver.frames(500.0);
    assert!(select.is_open());
    assert_eq!(content.bounding_rect().unwrap().unwrap(), card);
    let list = part(&driver, "select-content");
    let wrapper = list.parent().unwrap().unwrap();
    assert_eq!(
        wrapper.bounding_rect().unwrap(),
        list.bounding_rect().unwrap(),
        "the wrapper has no border and no padding"
    );
}

/// Nor do rules for the first child, the last or the next one see it.
#[test]
fn an_open_menu_is_no_first_last_or_next_child() {
    for class in [
        stack::classes::nested_popup_stack.as_ref(),
        stack::classes::nested_popup_next.as_ref(),
        stack::classes::nested_popup_ends.as_ref(),
    ] {
        let mut driver = driver(|| {
            view! {
                <div style="padding: 100px 250px">
                    <Popover>
                        <PopoverTrigger>"Filter"</PopoverTrigger>
                        <PopoverContent>
                            <p data-slot="first">"One"</p>
                            <div>
                                <DropdownMenu>
                                    <DropdownMenuTrigger>"More"</DropdownMenuTrigger>
                                    <DropdownMenuContent>
                                        <DropdownMenuItem>"Two"</DropdownMenuItem>
                                    </DropdownMenuContent>
                                </DropdownMenu>
                            </div>
                            <p data-slot="last">"Three"</p>
                        </PopoverContent>
                    </Popover>
                </div>
            }
        });
        driver.document.adopt_stylesheet(&stack::SHEET).unwrap();
        part(&driver, "popover-content").add_class(class).unwrap();
        open_popover(&mut driver);
        let boxes = |driver: &Driver| {
            ["popover-content", "first", "last"]
                .map(|name| part(driver, name).bounding_rect().unwrap().unwrap())
        };
        let before = boxes(&driver);
        driver.click(&part(&driver, "dropdown-menu-trigger"));
        driver.frames(500.0);
        assert!(is_hit(&driver, &part(&driver, "dropdown-menu-item")));
        assert_eq!(boxes(&driver), before, "{class}");
    }
}

/// A card with a transform or a filter is what a fixed element inside is
/// placed in and clipped by: the menu shows whole, and beside its trigger.
#[test]
fn a_card_that_clips_does_not_clip_the_menu() {
    let mut driver = driver(|| {
        view! {
            <div style="padding: 100px 250px">
                <Popover>
                    <PopoverTrigger>"Filter"</PopoverTrigger>
                    <PopoverContent>
                        <DropdownMenu>
                            <DropdownMenuTrigger>"More"</DropdownMenuTrigger>
                            <DropdownMenuContent>
                                <DropdownMenuItem>"One"</DropdownMenuItem>
                                <DropdownMenuItem>"Two"</DropdownMenuItem>
                                <DropdownMenuItem>"Three"</DropdownMenuItem>
                            </DropdownMenuContent>
                        </DropdownMenu>
                    </PopoverContent>
                </Popover>
            </div>
        }
    });
    let content = part(&driver, "popover-content");
    content.set_style("overflow", "hidden").unwrap();
    content.set_style("translate", "10px 0").unwrap();
    open_popover(&mut driver);
    let trigger = part(&driver, "dropdown-menu-trigger");
    driver.click(&trigger);
    driver.frames(500.0);
    let items = all(&driver.document.body(), "dropdown-menu-item");
    assert_eq!(items.len(), 3);
    assert!(items.iter().all(|item| is_hit(&driver, item)));
    let menu = part(&driver, "dropdown-menu-content");
    let (anchor, own) = (
        trigger.bounding_rect().unwrap().unwrap(),
        menu.bounding_rect().unwrap().unwrap(),
    );
    assert_eq!((own.x, own.y), (anchor.x, anchor.y + anchor.height + 4.0));
    let card = content.bounding_rect().unwrap().unwrap();
    assert!(own.y + own.height > card.y + card.height, "over its edge");
}

#[test]
fn a_select_in_a_popover_in_a_dialog_shows_above_both() {
    let select = Rc::new(std::cell::RefCell::new(None));
    let keep = select.clone();
    let mut driver = driver(move || {
        let select = SelectState::new(SelectOptions::default());
        *keep.borrow_mut() = Some(select.clone());
        view! {
            <Dialog>
                <DialogTrigger>"Edit"</DialogTrigger>
                <DialogContent>
                    <DialogTitle>"Edit"</DialogTitle>
                    <Popover>
                        <PopoverTrigger>"Filter"</PopoverTrigger>
                        <PopoverContent>{sizes(&select)}</PopoverContent>
                    </Popover>
                </DialogContent>
            </Dialog>
        }
    });
    let select = select.borrow_mut().take().unwrap();
    driver.click(&part(&driver, "dialog-trigger"));
    driver.frames(500.0);
    let content = open_popover(&mut driver);
    driver.click(&part(&driver, "select-trigger"));
    driver.frames(500.0);
    let items = all(&driver.document.body(), "select-item");
    assert!(items.iter().all(|item| is_hit(&driver, item)));
    driver.click(&items[2]);
    assert_eq!(select.value().as_deref(), Some("l"));
    driver.frames(500.0);
    assert!(content.is_popover_open().unwrap());
}

#[test]
fn a_menu_in_a_popover_shows_above_it_and_an_item_leaves_it_open() {
    let count = Rc::new(Cell::new(0));
    let counted = count.clone();
    let mut driver = driver(move || {
        view! {
            <div style="padding: 100px 250px">
                <Popover>
                    <PopoverTrigger>"Filter"</PopoverTrigger>
                    <PopoverContent>
                        <DropdownMenu>
                            <DropdownMenuTrigger>"More"</DropdownMenuTrigger>
                            <DropdownMenuContent>
                                <DropdownMenuItem on_select={move || counted.set(counted.get() + 1)}>
                                    "Duplicate"
                                </DropdownMenuItem>
                                <DropdownMenuSub>
                                    <DropdownMenuSubTrigger>"Share"</DropdownMenuSubTrigger>
                                    <DropdownMenuSubContent>
                                        <DropdownMenuItem>"Mail"</DropdownMenuItem>
                                    </DropdownMenuSubContent>
                                </DropdownMenuSub>
                            </DropdownMenuContent>
                        </DropdownMenu>
                        <p>"One"</p>
                        <p>"Two"</p>
                        <p>"Three"</p>
                    </PopoverContent>
                </Popover>
            </div>
        }
    });
    let content = open_popover(&mut driver);
    let trigger = part(&driver, "dropdown-menu-trigger");
    driver.click(&trigger);
    driver.frames(500.0);
    let item = part(&driver, "dropdown-menu-item");
    assert!(is_hit(&driver, &item));
    driver.click(&part(&driver, "dropdown-menu-sub-trigger"));
    driver.frames(500.0);
    let nested = slot(
        &part(&driver, "dropdown-menu-sub-content"),
        "dropdown-menu-item",
    )
    .unwrap();
    assert!(is_hit(&driver, &nested), "the submenu's item");
    driver.click(&item);
    assert_eq!(count.get(), 1);
    driver.frames(500.0);
    assert!(content.is_popover_open().unwrap());
    assert!(slot(&driver.document.body(), "dropdown-menu-content").is_none());
    assert!(trigger.has_focus().unwrap());
    assert!(page_takes_the_pointer(&driver));
}

/// A context menu's area may be inside a popover, or hold one: the menu
/// shows above the popover that was pressed, and on the page elsewhere.
#[test]
fn a_context_menu_shows_above_the_popover_that_was_pressed() {
    for around in [false, true] {
        let mut driver = driver(move || {
            let popover = |children: ViewNode| {
                view! {
                    <Popover>
                        <PopoverTrigger>"Filter"</PopoverTrigger>
                        <PopoverContent>{children}</PopoverContent>
                    </Popover>
                }
            };
            let menu = |area: ViewNode| {
                view! {
                    <ContextMenu>
                        <ContextMenuTrigger>{area}</ContextMenuTrigger>
                        <ContextMenuContent>
                            <ContextMenuItem>"Copy"</ContextMenuItem>
                        </ContextMenuContent>
                    </ContextMenu>
                }
            };
            let words = view! { <div style="height: 100px">"Words"</div> };
            let inner = if around {
                let popover = popover(words);
                menu(view! { <div style="height: 400px">{popover}</div> })
            } else {
                popover(menu(words))
            };
            view! { <div style="padding: 100px 250px">{inner}</div> }
        });
        let content = open_popover(&mut driver);
        let card = content.bounding_rect().unwrap().unwrap();
        // On the words, then on the card's own padding.
        let mut points = vec![(card.x + 40.0, card.y + 40.0)];
        if around {
            points.push((card.x + 6.0, card.y + 40.0));
        }
        for (x, y) in points {
            driver.right_click_at(x, y);
            driver.frames(500.0);
            let item = part(&driver, "context-menu-item");
            assert!(is_hit(&driver, &item), "around {around}, at {x}, {y}");
            driver.click(&item);
            assert!(content.is_popover_open().unwrap());
            driver.frames(500.0);
        }
        if around {
            // The press closes the popover; the menu shows on the page.
            driver.right_click_at(260.0, 450.0);
            driver.frames(500.0);
            assert!(!content.is_popover_open().unwrap());
            assert!(is_hit(&driver, &part(&driver, "context-menu-item")));
        }
    }
}

#[test]
fn a_tooltip_in_a_popover_shows_above_it() {
    let mut driver = driver(|| {
        view! {
            <div style="padding: 100px 250px">
                <Popover>
                    <PopoverTrigger>"Filter"</PopoverTrigger>
                    <PopoverContent>
                        <p>"One"</p>
                        <p>"Two"</p>
                        <p>"Three"</p>
                        <Tooltip>
                            <TooltipTrigger>"Copy"</TooltipTrigger>
                            <TooltipContent>"Copies the filter"</TooltipContent>
                        </Tooltip>
                    </PopoverContent>
                </Popover>
            </div>
        }
    });
    driver.document.adopt_stylesheet(&stack::SHEET).unwrap();
    part(&driver, "popover-content")
        .add_class(stack::classes::nested_popup_stack.as_ref())
        .unwrap();
    let content = open_popover(&mut driver);
    let card = content.bounding_rect().unwrap().unwrap();
    // Twice: the second time its container is mounted again.
    for _ in 0..2 {
        driver.hover(&part(&driver, "tooltip-trigger"));
        driver.frames(500.0);
        let tip = part(&driver, "tooltip-content");
        let own = tip.bounding_rect().unwrap().unwrap();
        assert!(own.y > card.y && own.y + own.height < card.y + card.height);
        assert!(is_hit(&driver, &tip));
        assert_eq!(content.bounding_rect().unwrap().unwrap(), card);
        let (x, y) = centre(&tip);
        driver.mouse(&[Move, Down, Up], x, y);
        assert!(content.is_popover_open().unwrap(), "a press on the tooltip");
        driver.mouse(&[Move], 5.0, 5.0);
        driver.frames(500.0);
        assert!(slot(&driver.document.body(), "tooltip-content").is_none());
    }
}

#[test]
fn a_tooltip_in_a_menu_in_a_popover_shows_each_time() {
    let mut driver = driver(|| {
        view! {
            <div style="padding: 100px 250px">
                <Popover>
                    <PopoverTrigger>"Filter"</PopoverTrigger>
                    <PopoverContent>
                        <DropdownMenu>
                            <DropdownMenuTrigger>"More"</DropdownMenuTrigger>
                            <DropdownMenuContent>
                                <DropdownMenuItem>"One"</DropdownMenuItem>
                                <DropdownMenuItem>"Two"</DropdownMenuItem>
                                <Tooltip>
                                    <TooltipTrigger>"Copy"</TooltipTrigger>
                                    <TooltipContent>"Copies"</TooltipContent>
                                </Tooltip>
                            </DropdownMenuContent>
                        </DropdownMenu>
                    </PopoverContent>
                </Popover>
            </div>
        }
    });
    let content = open_popover(&mut driver);
    for _ in 0..2 {
        driver.click(&part(&driver, "dropdown-menu-trigger"));
        driver.frames(500.0);
        driver.hover(&part(&driver, "tooltip-trigger"));
        driver.frames(500.0);
        assert!(is_hit(&driver, &part(&driver, "tooltip-content")));
        // The menu goes with its tooltip still showing.
        driver.press(Key::Escape);
        driver.frames(500.0);
        assert!(slot(&driver.document.body(), "tooltip-content").is_none());
        assert!(content.is_popover_open().unwrap());
    }
}

#[test]
fn a_select_in_a_hover_card_shows_above_it() {
    let mut driver = driver(|| {
        let select = SelectState::new(SelectOptions::default());
        view! {
            <div style="padding: 100px 250px">
                <HoverCard>
                    <HoverCardTrigger>"@div"</HoverCardTrigger>
                    <HoverCardContent>{sizes(&select)}</HoverCardContent>
                </HoverCard>
            </div>
        }
    });
    driver.hover(&part(&driver, "hover-card-trigger"));
    driver.frames(1200.0);
    let card = part(&driver, "hover-card-content");
    assert!(card.is_popover_open().unwrap());
    driver.click(&part(&driver, "select-trigger"));
    driver.frames(500.0);
    let items = all(&driver.document.body(), "select-item");
    assert!(items.iter().all(|item| is_hit(&driver, item)));
    driver.hover(&items[1]);
    driver.frames(1000.0);
    assert!(card.is_popover_open().unwrap(), "the list is the card's");
    driver.click(&items[1]);
    assert!(card.is_popover_open().unwrap());
}

/// A menu takes the page's pointer input, so the pointer leaves the card
/// without moving when it opens beside its trigger: the card and the menu
/// stay, and the card closes once the menu has and the pointer is elsewhere.
#[test]
fn a_menu_in_a_hover_card_stays_until_it_is_used() {
    let mut driver = driver(|| {
        view! {
            <div style="padding: 100px 250px">
                <HoverCard>
                    <HoverCardTrigger>"@div"</HoverCardTrigger>
                    <HoverCardContent>
                        <DropdownMenu>
                            <DropdownMenuTrigger>"More"</DropdownMenuTrigger>
                            <DropdownMenuContent>
                                <DropdownMenuItem>"Follow"</DropdownMenuItem>
                            </DropdownMenuContent>
                        </DropdownMenu>
                    </HoverCardContent>
                </HoverCard>
            </div>
        }
    });
    driver.hover(&part(&driver, "hover-card-trigger"));
    driver.frames(1200.0);
    let card = part(&driver, "hover-card-content");
    let trigger = part(&driver, "dropdown-menu-trigger");
    driver.click(&trigger);
    driver.frames(1000.0);
    assert!(card.is_popover_open().unwrap(), "the card stays");
    assert!(is_hit(&driver, &part(&driver, "dropdown-menu-item")));
    // Closed with the pointer still on the trigger: the card stays.
    driver.press(Key::Escape);
    driver.frames(1000.0);
    assert!(slot(&driver.document.body(), "dropdown-menu-content").is_none());
    assert!(
        card.is_popover_open().unwrap(),
        "the pointer is on the card"
    );
    // Closed by a press beside the card: the card follows.
    driver.click(&trigger);
    driver.frames(500.0);
    driver.mouse(&[Move, Down, Up], 5.0, 595.0);
    assert!(card.is_popover_open().unwrap(), "the press closes the menu");
    driver.frames(1000.0);
    assert!(!card.is_popover_open().unwrap(), "the pointer is elsewhere");
    assert!(page_takes_the_pointer(&driver));
}

/// A list still open when its popover closes would go on taking the page's
/// pointer input, unseen.
#[test]
fn a_popover_closes_the_list_open_in_it() {
    let (mut driver, select, popover) = select_in_a_popover(PopoverOptions::default());
    let content = open_popover(&mut driver);
    driver.click(&part(&driver, "select-trigger"));
    driver.frames(500.0);
    assert!(select.is_open() && !page_takes_the_pointer(&driver));
    with_document(&driver.document, || popover.set_open(false));
    driver.document.update_all().unwrap();
    assert!(!select.is_open());
    assert!(page_takes_the_pointer(&driver));
    driver.frames(500.0);
    assert!(!content.is_popover_open().unwrap());
    assert!(slot(&driver.document.body(), "select-content").is_none());
    assert!(part(&driver, "popover-trigger").has_focus().unwrap());
    // Both open again.
    open_popover(&mut driver);
    driver.click(&part(&driver, "select-trigger"));
    driver.frames(500.0);
    assert!(is_hit(&driver, &part(&driver, "select-item")));
}

#[test]
fn a_dialog_closes_the_list_open_in_it() {
    let kept = Rc::new(std::cell::RefCell::new(None));
    let keep = kept.clone();
    let mut driver = driver(move || {
        let select = SelectState::new(SelectOptions::default());
        let state = DialogState::new(DialogOptions::default());
        *keep.borrow_mut() = Some((select.clone(), state.clone()));
        view! {
            <Dialog state={state}>
                <DialogTrigger>"Edit"</DialogTrigger>
                <DialogContent>
                    <DialogTitle>"Edit"</DialogTitle>
                    {sizes(&select)}
                </DialogContent>
            </Dialog>
        }
    });
    let (select, dialog) = kept.borrow_mut().take().unwrap();
    driver.click(&part(&driver, "dialog-trigger"));
    driver.frames(500.0);
    driver.click(&part(&driver, "select-trigger"));
    driver.frames(500.0);
    assert!(select.is_open() && !page_takes_the_pointer(&driver));
    with_document(&driver.document, || dialog.set_open(false));
    driver.document.update_all().unwrap();
    assert!(!select.is_open());
    assert!(page_takes_the_pointer(&driver));
    driver.frames(500.0);
    assert!(slot(&driver.document.body(), "select-content").is_none());
    assert!(part(&driver, "dialog-trigger").has_focus().unwrap());
}

#[test]
fn a_modal_popover_stays_modal_after_a_choice_in_it() {
    let options = PopoverOptions {
        modal: true,
        ..PopoverOptions::default()
    };
    let (mut driver, select, popover) = select_in_a_popover(options);
    open_popover(&mut driver);
    assert!(!page_takes_the_pointer(&driver));
    driver.click(&part(&driver, "select-trigger"));
    driver.frames(500.0);
    driver.click(&part(&driver, "select-item"));
    driver.frames(500.0);
    assert_eq!(select.value().as_deref(), Some("s"));
    assert!(popover.is_open());
    assert!(!page_takes_the_pointer(&driver), "still modal");
    driver.press(Key::Escape);
    driver.frames(500.0);
    assert!(!popover.is_open());
    assert!(page_takes_the_pointer(&driver));
}
