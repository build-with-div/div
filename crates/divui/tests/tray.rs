//! A tray icon through `TestApp`: what the app shows, and what the user's
//! clicks and choices do. No icon reaches the desktop.

#![cfg(all(
    feature = "testing",
    feature = "tray",
    any(target_os = "linux", target_os = "windows")
))]

use div::menu::{Accelerator, Key, Menu, MenuItem, Modifiers, Role};
use div::prelude::*;
use div::testing::{TestApp, TrayClick};
use div::tray::{Tray, TrayHandle};
use div::Image;

fn picture(png: &'static [u8]) -> Image {
    Image::from_bytes(png).expect("an image")
}

fn quiet() -> Image {
    picture(include_bytes!("../../../brand/icon/favicon-32.png"))
}

fn busy() -> Image {
    picture(include_bytes!("../../../brand/icon/favicon-48.png"))
}

/// A mail app: its icon, tooltip and menu follow the number of unread
/// messages.
fn mail(menu_on_click: bool) -> ViewNode {
    let unread = create_signal(0);
    let muted = create_signal(false);
    let tray: TrayHandle = Tray::new(quiet())
        .on_click(move || unread.update(|unread| *unread += 1))
        .on_double_click(move || unread.set(0))
        .menu_on_click(menu_on_click)
        .menu(move || {
            Menu::new()
                .item(
                    MenuItem::new("Mark all as &read")
                        .accelerator(Accelerator::new(Modifiers::PRIMARY, Key::R))
                        .enabled(move || unread.get() > 0)
                        .on_select(move || unread.set(0)),
                )
                .submenu("&Notify", |menu| {
                    menu.item(
                        MenuItem::new("&Mute")
                            .checked(move || muted.get())
                            .on_select(move || muted.update(|muted| *muted = !*muted)),
                    )
                })
                .separator()
                .item(MenuItem::new("Remove icon"))
                .role(Role::CloseWindow)
                .item(MenuItem::new("Broken && loud").on_select(|| ()))
        })
        .show()
        .expect("the picture is an icon");
    create_effect(move || {
        let count = unread.get();
        tray.set_tooltip(format!("{count} unread"));
        let icon = if count == 0 { quiet() } else { busy() };
        tray.set_icon(icon).expect("the picture is an icon");
    });
    let place = move || {
        if tray.is_available() {
            "in the tray"
        } else {
            "no tray"
        }
    };
    view! {
        <p>{place()}</p>
        <button on:click={move |_| tray.remove()}>"Remove"</button>
    }
}

fn app(menu_on_click: bool) -> TestApp {
    TestApp::new(LogicalSize::new(300.0, 100.0)).mount(move || mail(menu_on_click))
}

#[test]
fn the_icon_the_tooltip_and_the_menu_follow_the_app() {
    let mut app = app(false);
    let tray = app.trays().remove(0);
    assert_eq!(tray.tooltip, "0 unread");
    assert_eq!(tray.icon, quiet());
    assert_eq!(
        tray.menu(),
        [
            "Mark all as read (disabled)",
            "Notify",
            "  [ ] Mute",
            "---",
            "Remove icon",
            "Close Window (disabled)",
            "Broken & loud",
        ]
    );

    app.click_tray(&tray, TrayClick::Primary);
    let now = app.trays().remove(0);
    assert_eq!(now.tooltip, "1 unread");
    assert_eq!(now.icon, busy());
    assert_eq!(now.menu()[0], "Mark all as read");

    app.choose_tray_item(&tray, "Mute");
    app.choose_tray_item(&tray, "Mark all as read");
    let now = app.trays().remove(0);
    assert_eq!(now.tooltip, "0 unread");
    assert_eq!(now.icon, quiet());
    assert_eq!(now.menu()[2], "  [x] Mute");

    app.click_tray(&tray, TrayClick::Double);
    assert_eq!(app.trays()[0].tooltip, "0 unread", "a click, then a double");
    // Both open or do nothing here; the app hears of neither.
    app.click_tray(&tray, TrayClick::Middle);
    app.click_tray(&tray, TrayClick::Secondary);
    assert_eq!(app.trays()[0].tooltip, "0 unread");
}

#[test]
fn a_view_can_show_whether_the_desktop_has_a_tray() {
    let mut app = app(false);
    assert!(app.find_text("no tray").is_some());
    let tray = app.trays().remove(0);
    app.set_tray_available(&tray, true);
    assert!(app.find_text("in the tray").is_some());
    app.set_tray_available(&tray, false);
    assert!(app.find_text("no tray").is_some());

    app.set_tray_available(&tray, true);
    app.click(&app.by_role("button", "Remove"));
    assert!(app.trays().is_empty());
    assert!(app.find_text("no tray").is_some());
}

#[test]
fn a_click_can_open_the_menu_instead() {
    let mut app = app(true);
    let tray = app.trays().remove(0);
    app.click_tray(&tray, TrayClick::Primary);
    assert_eq!(app.trays()[0].tooltip, "0 unread");
}

#[test]
#[should_panic(expected = "no enabled item `Mark all as read`")]
fn a_disabled_item_cannot_be_chosen() {
    let mut app = app(false);
    let tray = app.trays().remove(0);
    app.choose_tray_item(&tray, "Mark all as read");
}

#[test]
fn quit_in_the_menu_ends_the_app() {
    let mut app = TestApp::new(LogicalSize::new(100.0, 100.0)).mount(|| {
        Tray::new(quiet())
            .menu(|| Menu::new().role(Role::About).role(Role::Quit))
            .show()
            .expect("the picture is an icon");
        view! { <p>"Notes"</p> }
    });
    let tray = app.trays().remove(0);
    assert_eq!(tray.menu()[0], "About Test app");
    assert!(!app.exit_requested());
    let quit = tray.menu().remove(1);
    app.choose_tray_item(&tray, &quit);
    assert!(app.exit_requested());
}

#[test]
fn the_icons_go_with_the_last_test_app_of_the_thread() {
    let first = app(false);
    assert_eq!(first.trays().len(), 1);
    drop(first);
    let second = TestApp::new(LogicalSize::new(100.0, 100.0)).mount(|| view! { <p>"Empty"</p> });
    assert!(second.trays().is_empty());
}
