use std::process::Command;
use std::rc::Rc;

use div::prelude::create_signal;
use div_components::primitives::{
    CommandOptions, CommandState, Controllable, MenuOptions, MenubarState, SwitchOptions,
    SwitchState, ToggleOptions, ToggleState,
};

#[test]
fn caller_owned_signals() {
    let checked = create_signal(false);
    let switch = SwitchState::new(SwitchOptions {
        checked: Some(checked),
        ..Default::default()
    });
    switch.toggle();
    switch.clone().toggle();
    assert!(!checked.get());
    checked.set(true);
    assert!(switch.is_checked());

    let bound = SwitchState::new(SwitchOptions {
        checked: Some(checked),
        on_checked_change: Some(Rc::new(move |next| checked.set(next))),
        ..Default::default()
    });
    bound.toggle();
    assert!(!switch.is_checked());

    let local = SwitchState::new(SwitchOptions::default());
    local.toggle();
    assert!(local.is_checked());

    let toggle = ToggleState::new(ToggleOptions {
        pressed: Some(checked),
        ..Default::default()
    });
    toggle.toggle();
    assert!(!toggle.is_pressed());

    let command = CommandState::new(CommandOptions {
        search: Some(create_signal("saved".to_owned())),
        value: Some(create_signal(String::new())),
        ..Default::default()
    });
    command.set_search("new");
    assert_eq!(command.search(), "saved");

    let menu = MenubarState::new().menu(MenuOptions {
        open: Some(checked),
        ..Default::default()
    });
    assert!(!menu.is_open());

    let raw = Controllable::controlled(checked, None);
    raw.set(true);
    assert!(!raw.get());
}

#[test]
fn debug_builds_warn_once_per_missing_callback() {
    // Capture only this fixture's stderr, including construction and repeated use.
    let output = Command::new(std::env::current_exe().unwrap())
        .args(["--exact", "caller_owned_signals", "--nocapture"])
        .output()
        .unwrap();
    let stderr = String::from_utf8(output.stderr).unwrap();
    assert!(output.status.success(), "{stderr}");
    let warnings: Vec<_> = stderr
        .lines()
        .filter(|line| line.starts_with("div-components:"))
        .collect();
    if cfg!(debug_assertions) {
        assert_eq!(warnings.len(), 6, "{stderr}");
        for (warning, component, prop) in [
            (warnings[0], "Switch", "checked"),
            (warnings[1], "Toggle", "pressed"),
            (warnings[2], "Command", "search"),
            (warnings[3], "Command", "value"),
            (warnings[4], "MenubarMenu", "open"),
        ] {
            assert!(warning.contains(component), "{warning}");
            assert!(warning.contains(&format!("`{prop}`")), "{warning}");
            assert!(
                warning.contains(&format!("`on_{prop}_change`")),
                "{warning}"
            );
        }
        assert!(warnings[5].contains("Controllable::controlled"));
        assert!(warnings[5].contains("Some(on_change)"));
    } else {
        assert!(warnings.is_empty(), "{stderr}");
    }
}
