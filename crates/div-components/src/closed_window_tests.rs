//! A closed window frees its document, whatever its components were doing.

use div::prelude::*;

use crate::primitives::popover::tests::Driver;
use crate::primitives::{SelectOptions, SelectState};
use crate::test_support::slot;
use crate::*;

/// Mount `view`, let `act` use the page, close the window, and check that
/// its document is gone.
fn closes(name: &str, view: impl FnOnce() -> ViewNode, act: impl FnOnce(&mut Driver)) {
    let viewport = ViewportMetrics::from_logical_size(800.0, 600.0, 1.0).unwrap();
    let mut app = HeadlessApp::new(viewport).unwrap();
    app.mount(|| with_theme(Theme::LIGHT, view)).unwrap();
    let root = app.document().document_element().downgrade();
    let mut driver = Driver::new(app.document().clone());
    driver.frames(32.0);
    act(&mut driver);
    drop(driver);
    assert!(root.upgrade().is_some());
    drop(app);
    assert!(root.upgrade().is_none(), "{name} keeps the document");
}

fn part(driver: &Driver, name: &str) -> Element {
    slot(&driver.document.body(), name).unwrap_or_else(|| panic!("no {name}"))
}

fn popover(modal: bool) -> ViewNode {
    view! {
        <div style="padding: 100px 300px">
            <Popover modal={modal}>
                <PopoverTrigger>"Open"</PopoverTrigger>
                <PopoverContent><p>"Dimensions"</p></PopoverContent>
            </Popover>
        </div>
    }
}

fn open_popover(driver: &mut Driver) {
    let trigger = part(driver, "popover-trigger");
    driver.click(&trigger);
    driver.frames(200.0);
    assert!(part(driver, "popover-content").is_popover_open().unwrap());
}

#[test]
fn a_popover() {
    closes("a closed popover", || popover(false), |_| ());
    closes("an open popover", || popover(false), open_popover);
}

/// Closing the window while the popover holds the page ends quietly.
#[test]
fn an_open_modal_popover() {
    closes(
        "a modal popover",
        || popover(true),
        |driver| {
            open_popover(driver);
            let trigger = part(driver, "popover-trigger");
            let hidden = trigger.get_attribute("aria-hidden").unwrap();
            assert_eq!(hidden.as_deref(), Some("true"));
        },
    );
}

/// The scope that ends may do so with no document current. The page is as
/// before the popover opened.
#[test]
fn a_modal_popover_lets_go_of_the_page_without_a_current_document() {
    let document = Document::new(800, 600).unwrap();
    let mut scope = None;
    with_document(&document, || {
        scope = Some(create_scope(|| {
            mount_view(&document.body(), popover(true));
        }));
    });
    document.update_all().unwrap();
    let mut driver = Driver::new(document);
    driver.frames(32.0);
    open_popover(&mut driver);
    let trigger = part(&driver, "popover-trigger");
    dispose_scope(scope.unwrap());
    assert_eq!(trigger.get_attribute("aria-hidden").unwrap(), None);
    let style = driver.document.body().get_attribute("style").unwrap();
    assert!(!style.unwrap_or_default().contains("pointer-events"));
}

#[test]
fn a_hover_card_and_a_tooltip() {
    closes(
        "a hover card",
        || {
            view! {
                <div style="padding: 100px 300px">
                    <HoverCard>
                        <HoverCardTrigger>"@nextjs"</HoverCardTrigger>
                        <HoverCardContent><p>"The React Framework"</p></HoverCardContent>
                    </HoverCard>
                </div>
            }
        },
        |driver| {
            let trigger = part(driver, "hover-card-trigger");
            driver.hover(&trigger);
            driver.frames(1200.0);
            assert!(part(driver, "hover-card-content")
                .is_popover_open()
                .unwrap());
        },
    );
    closes(
        "a tooltip",
        || {
            view! {
                <div style="padding: 100px 300px">
                    <Tooltip>
                        <TooltipTrigger><button data-slot="delete">"Delete"</button></TooltipTrigger>
                        <TooltipContent><p>"Delete the row"</p></TooltipContent>
                    </Tooltip>
                </div>
            }
        },
        |driver| {
            let trigger = part(driver, "delete");
            driver.hover(&trigger);
            driver.frames(1200.0);
            part(driver, "tooltip-content");
        },
    );
}

#[test]
fn a_menu_a_select_and_a_dialog() {
    closes(
        "a menu",
        || {
            view! {
                <div style="padding: 100px 200px">
                    <DropdownMenu>
                        <DropdownMenuTrigger><button>"Open"</button></DropdownMenuTrigger>
                        <DropdownMenuContent>
                            <DropdownMenuItem>"Profile"</DropdownMenuItem>
                            <DropdownMenuItem>"Billing"</DropdownMenuItem>
                        </DropdownMenuContent>
                    </DropdownMenu>
                </div>
            }
        },
        |driver| {
            let trigger = part(driver, "dropdown-menu-trigger");
            driver.click(&trigger);
            driver.frames(200.0);
            part(driver, "dropdown-menu-content");
        },
    );
    closes(
        "a select",
        || {
            let state = SelectState::new(SelectOptions::default());
            view! {
                <div style="padding: 100px 200px">
                    <Select state={state}>
                        <SelectTrigger><SelectValue placeholder={"Theme"} /></SelectTrigger>
                        <SelectContent>
                            <SelectItem value={"light"}>"Light"</SelectItem>
                            <SelectItem value={"dark"}>"Dark"</SelectItem>
                        </SelectContent>
                    </Select>
                </div>
            }
        },
        |driver| {
            let trigger = part(driver, "select-trigger");
            driver.click(&trigger);
            driver.frames(200.0);
            part(driver, "select-content");
        },
    );
    closes(
        "a dialog",
        || {
            view! {
                <Dialog>
                    <DialogTrigger>"Open"</DialogTrigger>
                    <DialogContent>
                        <DialogTitle>"Edit profile"</DialogTitle>
                        <DialogDescription>"Make changes here."</DialogDescription>
                    </DialogContent>
                </Dialog>
            }
        },
        |driver| {
            let trigger = part(driver, "dialog-trigger");
            driver.click(&trigger);
            driver.frames(200.0);
            part(driver, "dialog-content");
        },
    );
}

/// What an item runs may hold its menu, and an item that goes away takes
/// that along.
#[test]
fn a_menu_whose_items_hold_it() {
    use crate::primitives::{MenuOptions, MenuState, OnSelect};
    closes(
        "a menu held by its item",
        || {
            let state = MenuState::new(MenuOptions::default());
            let held = state.clone();
            let choose = OnSelect::from(move || held.set_open(false));
            let sub = state.sub(MenuOptions::default());
            let trigger = Element::create(&current_document(), "button").unwrap();
            state.attach_trigger(&trigger);
            let content = state.content();
            let item = state.item(false, Some(choose));
            content.append_child(&item).unwrap();
            content.append_child(&sub.sub_trigger(false)).unwrap();
            view! { <div>{trigger}</div> }
        },
        |_| (),
    );
}

/// A toast raised from a listener, as an app does.
#[test]
fn a_toast_with_buttons() {
    closes(
        "a toast",
        || {
            view! {
                <div style="padding: 100px 300px">
                    <button
                        data-slot="save"
                        on:click={|_| {
                            let options = ToastOptions::new("Saved").action("Undo", || ());
                            toast(options.close_button()).expect("a toaster");
                        }}
                    >
                        "Save"
                    </button>
                    <Toaster />
                </div>
            }
        },
        |driver| {
            let save = part(driver, "save");
            driver.click(&save);
            driver.frames(200.0);
            let toaster = part(driver, "sonner");
            assert!(toaster.first_child().unwrap().is_some());
        },
    );
}
