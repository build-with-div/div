//! Tray icons on macOS: status items at the right end of the menu bar.
//!
//! An item with a menu that a click opens gives the menu to AppKit, which
//! opens it when a button goes down, as for every other item there. Any other
//! item reports its clicks, and opens its menu, if it has one, for a
//! secondary click: the right button, or the left one with Control held.

use super::{Notify, TrayCommand, TrayEvent, TrayId, TrayOptions};
use crate::macos::{icon, menu};
use crate::PlatformError;
use muda::ContextMenu;
use objc2::rc::Retained;
use objc2::runtime::{AnyObject, NSObject};
use objc2::{define_class, msg_send, sel, DefinedClass, MainThreadMarker, MainThreadOnly};
use objc2_app_kit::{
    NSAccessibility, NSApplication, NSEvent, NSEventMask, NSEventModifierFlags, NSEventType,
    NSMenu, NSStatusBar, NSStatusItem,
};
use objc2_foundation::NSString;
use std::cell::RefCell;
use std::collections::BTreeMap;
use std::rc::{Rc, Weak};

/// The width AppKit gives an item as wide as the bar is high
/// (`NSSquareStatusItemLength`).
const SQUARE: f64 = -2.0;

/// The side of an icon in points: Apple's guidelines give a menu bar icon 22
/// points at most, of which the picture takes 18.
const ICON: f64 = 18.0;

/// What a click on an item without an open menu means.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Press {
    Report(TrayEvent),
    OpenMenu,
}

/// `button` is AppKit's number of the button that was let go, and `count` how
/// many clicks it has made in a row.
fn press(button: isize, control: bool, count: isize, has_menu: bool) -> Press {
    Press::Report(match button {
        0 if !control && count % 2 == 0 => TrayEvent::DoubleClick,
        0 if !control => TrayEvent::Click,
        0 | 1 if has_menu => return Press::OpenMenu,
        0 | 1 => TrayEvent::SecondaryClick,
        _ => TrayEvent::MiddleClick,
    })
}

struct Item {
    native: Retained<NSStatusItem>,
    options: TrayOptions,
    /// Kept for as long as AppKit may show it.
    menu: Option<muda::Menu>,
    /// The button does not keep its target alive.
    _target: Retained<ClickTarget>,
}

struct Shared {
    items: RefCell<BTreeMap<TrayId, Item>>,
    notify: Notify,
}

struct Clicked {
    id: TrayId,
    shared: Weak<Shared>,
}

define_class!(
    // SAFETY:
    // - `NSObject` has no requirements for its subclasses.
    // - `ClickTarget` does not implement `Drop`.
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[ivars = Clicked]
    struct ClickTarget;

    impl ClickTarget {
        // SAFETY: an action gets its sender and returns nothing.
        #[unsafe(method(clicked:))]
        fn clicked(&self, _sender: Option<&AnyObject>) {
            let Clicked { id, shared } = self.ivars();
            if let Some(shared) = shared.upgrade() {
                shared.clicked(*id, self.mtm());
            }
        }
    }
);

impl Shared {
    fn clicked(&self, id: TrayId, mtm: MainThreadMarker) {
        let event = NSApplication::sharedApplication(mtm).currentEvent();
        let (button, control, count) = event.map_or((0, false, 1), |event| {
            let control = event
                .modifierFlags()
                .contains(NSEventModifierFlags::Control);
            (button_of(&event), control, clicks_of(&event))
        });
        let open = {
            let items = self.items.borrow();
            let Some(item) = items.get(&id) else {
                return;
            };
            match press(button, control, count, item.menu.is_some()) {
                Press::Report(event) => {
                    drop(items);
                    return (self.notify)(id, event);
                }
                Press::OpenMenu => item.native.clone(),
            }
        };
        let menu = {
            let items = self.items.borrow();
            items.get(&id).and_then(|item| native(item.menu.as_ref()?))
        };
        // An item with a menu opens it when it is pressed. The app can change
        // its icons while the menu is open, so nothing is borrowed here.
        open.setMenu(menu.as_deref());
        if let Some(button) = open.button(mtm) {
            // SAFETY: the sender may be nothing.
            unsafe { button.performClick(None) };
        }
        open.setMenu(None);
    }

    fn apply(self: &Rc<Self>, id: TrayId, command: TrayCommand, mtm: MainThreadMarker) {
        match command {
            TrayCommand::Show(options) => {
                let shown = self.show(id, options, mtm);
                if let Err(error) = &shown {
                    eprintln!("div: showing a tray icon: {error}");
                }
                (self.notify)(id, TrayEvent::Available(shown.is_ok()));
            }
            TrayCommand::Remove => {
                let item = self.items.borrow_mut().remove(&id);
                drop(item);
            }
            command => {
                let mut items = self.items.borrow_mut();
                if let Some(item) = items.get_mut(&id) {
                    let menu = matches!(command, TrayCommand::SetMenu(_));
                    item.options.change(command);
                    if menu {
                        item.build_menu(id);
                    }
                    item.draw(mtm);
                }
            }
        }
    }

    fn show(
        self: &Rc<Self>,
        id: TrayId,
        options: TrayOptions,
        mtm: MainThreadMarker,
    ) -> Result<(), PlatformError> {
        let mut items = self.items.borrow_mut();
        if let Some(item) = items.get_mut(&id) {
            item.options = options;
            item.build_menu(id);
            item.draw(mtm);
            return Ok(());
        }
        let native = NSStatusBar::systemStatusBar().statusItemWithLength(SQUARE);
        let button = native
            .button(mtm)
            .ok_or_else(|| PlatformError::Window("tray: the item has no button".into()))?;
        let target = ClickTarget::alloc(mtm).set_ivars(Clicked {
            id,
            shared: Rc::downgrade(self),
        });
        // SAFETY: `init` of `NSObject` has this signature.
        let target: Retained<ClickTarget> = unsafe { msg_send![super(target), init] };
        // SAFETY: the target has the method and lives as long as the item.
        unsafe {
            button.setTarget(Some(&target));
            button.setAction(Some(sel!(clicked:)));
        }
        button.sendActionOn(
            NSEventMask::LeftMouseUp | NSEventMask::RightMouseUp | NSEventMask::OtherMouseUp,
        );
        let mut item = Item {
            native,
            options,
            menu: None,
            _target: target,
        };
        item.build_menu(id);
        item.draw(mtm);
        items.insert(id, item);
        Ok(())
    }
}

/// The button of a mouse event, or the first for a press from the keyboard or
/// from a screen reader. The event's type tells the first two apart: another
/// program may send a press of the right button without its number.
fn button_of(event: &NSEvent) -> isize {
    match event.r#type() {
        NSEventType::RightMouseDown | NSEventType::RightMouseUp => 1,
        NSEventType::OtherMouseDown | NSEventType::OtherMouseUp => event.buttonNumber(),
        _ => 0,
    }
}

/// AppKit raises an exception when another event is asked for its clicks.
fn clicks_of(event: &NSEvent) -> isize {
    if is_mouse(event) {
        event.clickCount()
    } else {
        1
    }
}

fn is_mouse(event: &NSEvent) -> bool {
    matches!(
        event.r#type(),
        NSEventType::LeftMouseDown
            | NSEventType::LeftMouseUp
            | NSEventType::RightMouseDown
            | NSEventType::RightMouseUp
            | NSEventType::OtherMouseDown
            | NSEventType::OtherMouseUp
    )
}

fn native(menu: &muda::Menu) -> Option<Retained<NSMenu>> {
    // SAFETY: muda returns its own live `NSMenu`, and this is the main
    // thread, as for everything here.
    unsafe { Retained::retain(menu.ns_menu().cast::<NSMenu>()) }
}

impl Item {
    fn build_menu(&mut self, id: TrayId) {
        let menu = if self.options.menu.is_empty() {
            None
        } else {
            menu::for_tray(id, &self.options.menu)
                .inspect_err(|error| eprintln!("div: the menu of a tray icon: {error}"))
                .ok()
        };
        let opens = self.options.menu_on_click;
        let on_click = menu.as_ref().filter(|_| opens).and_then(native);
        self.native.setMenu(on_click.as_deref());
        // Drops the last menu only now that AppKit no longer has it.
        self.menu = menu;
    }

    fn draw(&self, mtm: MainThreadMarker) {
        let Some(button) = self.native.button(mtm) else {
            return;
        };
        button.setImage(icon::picture(&self.options.icon, ICON).as_deref());
        let text = |text: &str| (!text.is_empty()).then(|| NSString::from_str(text));
        button.setToolTip(text(&self.options.tooltip).as_deref());
        button.setAccessibilityTitle(text(&self.options.title).as_deref());
    }
}

impl Drop for Item {
    fn drop(&mut self) {
        NSStatusBar::systemStatusBar().removeStatusItem(&self.native);
    }
}

/// The app's tray icons. Dropping it takes them off the menu bar.
pub(crate) struct Trays {
    shared: Rc<Shared>,
    mtm: MainThreadMarker,
}

impl Trays {
    /// `notify` hears from the icons. Call it on the event loop's thread.
    pub(crate) fn new(notify: Notify) -> Result<Self, PlatformError> {
        let mtm = MainThreadMarker::new()
            .ok_or_else(|| PlatformError::Window("tray: not on the main thread".into()))?;
        let items = RefCell::default();
        Ok(Self {
            shared: Rc::new(Shared { items, notify }),
            mtm,
        })
    }

    pub(crate) fn apply(&mut self, id: TrayId, command: TrayCommand) {
        self.shared.apply(id, command, self.mtm);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clicks_are_told_apart() {
        let report = Press::Report;
        for (button, control, count, has_menu, expected) in [
            (0, false, 1, true, report(TrayEvent::Click)),
            (0, false, 2, true, report(TrayEvent::DoubleClick)),
            (0, false, 3, true, report(TrayEvent::Click)),
            (0, true, 1, true, Press::OpenMenu),
            (0, true, 1, false, report(TrayEvent::SecondaryClick)),
            (1, false, 1, true, Press::OpenMenu),
            (1, false, 2, false, report(TrayEvent::SecondaryClick)),
            (2, false, 1, true, report(TrayEvent::MiddleClick)),
        ] {
            assert_eq!(press(button, control, count, has_menu), expected);
        }
    }
}
