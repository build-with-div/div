//! What the menu bar's items are called by, and the keys they take.
//!
//! Nothing here calls the system, so the tests also run on Windows, which has
//! the same menu crate.

use crate::tray::TrayId;
use crate::{MenuEntry, WindowId};
use muda::accelerator::Accelerator;
use muda::MenuId;

/// Whose menu an item is in.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Owner {
    Window(WindowId),
    #[cfg_attr(not(feature = "tray"), allow(dead_code))]
    Tray(TrayId),
}

/// What the user chose in a menu.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Choice {
    Item { owner: Owner, item: u32 },
    Quit,
}

pub(crate) const QUIT: &str = "quit";

pub(crate) fn item_id(owner: Owner, item: u32) -> MenuId {
    MenuId::new(match owner {
        Owner::Window(window) => format!("window:{}:{item}", window.0),
        Owner::Tray(tray) => format!("tray:{}:{item}", tray.0),
    })
}

pub(crate) fn choice(id: &MenuId) -> Option<Choice> {
    if id.as_ref() == QUIT {
        return Some(Choice::Quit);
    }
    let (kind, rest) = id.as_ref().split_once(':')?;
    let (owner, item) = rest.split_once(':')?;
    let owner = match kind {
        "window" => Owner::Window(WindowId(owner.parse().ok()?)),
        "tray" => Owner::Tray(TrayId(owner.parse().ok()?)),
        _ => return None,
    };
    let item = item.parse().ok()?;
    Some(Choice::Item { owner, item })
}

/// The key equivalent for a shortcut such as `Ctrl+Shift+N`. macOS chooses
/// the item itself when the keys are pressed, so the page does not see them.
///
/// `None` for a key the menu cannot name, and for a key without Command or
/// Control: a menu must not take a letter, Enter or Delete from a text
/// field. The app still matches those itself.
pub(crate) fn accelerator(shortcut: &str) -> Option<Accelerator> {
    let (modifiers, key) = match shortcut.rsplit_once('+') {
        Some((modifiers, key)) => (modifiers, key),
        None => ("", shortcut),
    };
    let function_key = key
        .strip_prefix('F')
        .is_some_and(|number| number.parse::<u8>().is_ok());
    let command = modifiers
        .split('+')
        .any(|modifier| matches!(modifier, "Ctrl" | "Cmd" | "Super"));
    if !command && !function_key {
        return None;
    }
    let key = match key {
        "Del" => "Delete",
        "Ins" => "Insert",
        "PgUp" => "PageUp",
        "PgDn" => "PageDown",
        "PrtSc" => "PrintScreen",
        key => key,
    };
    let shortcut = if modifiers.is_empty() {
        key.to_owned()
    } else {
        format!("{modifiers}+{key}")
    };
    shortcut.parse().ok()
}

/// Whether an item of `entries`, or of a menu in them, has the keys of
/// `shortcut`.
pub(crate) fn takes(entries: &[MenuEntry], shortcut: &str) -> bool {
    let wanted = accelerator(shortcut);
    wanted.is_some()
        && entries.iter().any(|entry| match entry {
            MenuEntry::Submenu { entries, .. } => takes(entries, shortcut),
            MenuEntry::Item {
                accelerator: Some(own),
                ..
            } => accelerator(own) == wanted,
            MenuEntry::Item { .. } | MenuEntry::Separator => false,
        })
}

/// `text` as a label that shows it unchanged: a single `&` marks the letter
/// after it, and is not shown.
pub(crate) fn literal(text: &str) -> String {
    text.replace('&', "&&")
}

/// Whether the bar has a menu named `name` among `entries`.
pub(crate) fn has_menu(entries: &[MenuEntry], name: &str) -> bool {
    entries.iter().any(|entry| match entry {
        MenuEntry::Submenu { label, .. } | MenuEntry::Item { label, .. } => {
            label.replace('&', "").trim().eq_ignore_ascii_case(name)
        }
        MenuEntry::Separator => false,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use muda::accelerator::{Code, Modifiers};

    #[test]
    fn an_id_names_the_owner_and_the_item() {
        for owner in [Owner::Window(WindowId(7)), Owner::Tray(TrayId(7))] {
            let item = 42;
            assert_eq!(
                choice(&item_id(owner, item)),
                Some(Choice::Item { owner, item })
            );
        }
        assert_eq!(choice(&MenuId::new(QUIT)), Some(Choice::Quit));
        assert_eq!(choice(&MenuId::new("other")), None);
    }

    /// The names are those `divui`'s `Accelerator` writes.
    #[test]
    fn a_shortcut_becomes_the_keys_it_names() {
        for (shortcut, modifiers, key) in [
            ("Cmd+N", Modifiers::SUPER, Code::KeyN),
            (
                "Shift+Cmd+N",
                Modifiers::SHIFT | Modifiers::SUPER,
                Code::KeyN,
            ),
            (
                "Ctrl+Alt+PgUp",
                Modifiers::CONTROL | Modifiers::ALT,
                Code::PageUp,
            ),
            ("Cmd+Del", Modifiers::SUPER, Code::Delete),
            ("Cmd+7", Modifiers::SUPER, Code::Digit7),
            ("Cmd+,", Modifiers::SUPER, Code::Comma),
            ("F5", Modifiers::empty(), Code::F5),
            ("Shift+F5", Modifiers::SHIFT, Code::F5),
        ] {
            assert_eq!(
                accelerator(shortcut),
                Some(Accelerator::new(Some(modifiers), key)),
                "{shortcut}"
            );
        }
    }

    #[test]
    fn a_name_keeps_its_ampersand() {
        assert_eq!(literal("Pen & Ink"), "Pen && Ink");
        assert_eq!(literal("Notes"), "Notes");
    }

    #[test]
    fn a_menu_takes_no_key_that_text_needs() {
        for shortcut in [
            "N",
            "Shift+N",
            "Alt+N",
            "Del",
            "Enter",
            "Ctrl+\u{e9}",
            "F",
            "Cmd+",
        ] {
            assert!(accelerator(shortcut).is_none(), "{shortcut}");
        }
    }

    #[test]
    fn the_apps_own_menus_come_before_the_standard_window_menu() {
        let item = |label: &str, accelerator: Option<&str>| MenuEntry::Item {
            id: 1,
            label: label.into(),
            accelerator: accelerator.map(Into::into),
            enabled: true,
            checked: None,
        };
        let menu = |label: &str, entries| MenuEntry::Submenu {
            label: label.into(),
            enabled: true,
            entries,
        };
        let entries = [
            menu(
                "&File",
                vec![
                    item("New", None),
                    MenuEntry::Separator,
                    menu("Tabs", vec![item("Close Tab", Some("Cmd+W"))]),
                ],
            ),
            MenuEntry::Separator,
        ];
        assert!(takes(&entries, "Cmd+W"));
        assert!(!takes(&entries, "Cmd+M"));
        assert!(!takes(&entries, "Shift+Cmd+W"));
        assert!(has_menu(&entries, "File"));
        // Only the bar's own menus count.
        assert!(!has_menu(&entries, "Tabs"));
        assert!(!has_menu(&entries, "Window"));
        assert!(has_menu(&[menu("&Window", Vec::new())], "Window"));
    }
}
