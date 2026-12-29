//! Native keys against pinned Chromium 147
//! (`tests/fidelity/fixtures/native-keys-v1`).

// Chrome's keys are not recorded on macOS.
#![cfg_attr(target_os = "macos", allow(dead_code, unused_imports))]

use super::*;
use serde_json::Value;
use winit::platform::scancode::PhysicalKeyExtScancode;

fn plain(modifiers: Modifiers) -> String {
    [
        (modifiers.shift, 'S'),
        (modifiers.control, 'C'),
        (modifiers.alt, 'A'),
        (modifiers.meta, 'M'),
    ]
    .into_iter()
    .filter_map(|(set, letter)| set.then_some(letter))
    .collect()
}

/// The location winit reports for a code, as its platform code derives it.
fn location_of(code: &str) -> WinitLocation {
    match code {
        code if code.starts_with("Numpad") => WinitLocation::Numpad,
        "ShiftLeft" | "ControlLeft" | "AltLeft" | "MetaLeft" => WinitLocation::Left,
        "ShiftRight" | "ControlRight" | "AltRight" | "MetaRight" => WinitLocation::Right,
        _ => WinitLocation::Standard,
    }
}

/// winit's logical key for a DOM key name.
fn logical(name: &str) -> Key {
    let named = [
        NamedKey::Alt,
        NamedKey::AltGraph,
        NamedKey::CapsLock,
        NamedKey::Control,
        NamedKey::NumLock,
        NamedKey::ScrollLock,
        NamedKey::Shift,
        NamedKey::Super,
        NamedKey::Enter,
        NamedKey::Tab,
        NamedKey::Space,
        NamedKey::ArrowDown,
        NamedKey::ArrowLeft,
        NamedKey::ArrowRight,
        NamedKey::ArrowUp,
        NamedKey::End,
        NamedKey::Home,
        NamedKey::PageDown,
        NamedKey::PageUp,
        NamedKey::Backspace,
        NamedKey::Clear,
        NamedKey::Delete,
        NamedKey::Insert,
        NamedKey::ContextMenu,
        NamedKey::Escape,
        NamedKey::Pause,
        NamedKey::PrintScreen,
        NamedKey::BrowserBack,
        NamedKey::BrowserFavorites,
        NamedKey::BrowserForward,
        NamedKey::BrowserHome,
        NamedKey::BrowserRefresh,
        NamedKey::BrowserSearch,
        NamedKey::BrowserStop,
        NamedKey::AudioVolumeDown,
        NamedKey::AudioVolumeMute,
        NamedKey::AudioVolumeUp,
        NamedKey::MediaPlayPause,
        NamedKey::MediaStop,
        NamedKey::MediaTrackNext,
        NamedKey::MediaTrackPrevious,
        NamedKey::LaunchMail,
        NamedKey::LaunchMediaPlayer,
        NamedKey::LaunchApplication1,
        NamedKey::LaunchApplication2,
        NamedKey::F1,
        NamedKey::F2,
        NamedKey::F3,
        NamedKey::F4,
        NamedKey::F5,
        NamedKey::F6,
        NamedKey::F7,
        NamedKey::F8,
        NamedKey::F9,
        NamedKey::F10,
        NamedKey::F11,
        NamedKey::F12,
        NamedKey::F13,
        NamedKey::F14,
        NamedKey::F15,
        NamedKey::F16,
        NamedKey::F17,
        NamedKey::F18,
        NamedKey::F19,
        NamedKey::F20,
        NamedKey::F21,
        NamedKey::F22,
        NamedKey::F23,
        NamedKey::F24,
    ]
    .into_iter()
    .map(Key::Named)
    .find(|key| key_text(key).as_deref() == Some(name));
    named.unwrap_or_else(|| {
        assert_eq!(name.chars().count(), 1, "winit has no key named {name}");
        Key::Character(name.into())
    })
}

/// Every key of the capture gets the key, code, key code, location and
/// modifier flags Chromium gives it.
fn check(physical_key: impl Fn(&Value) -> Option<WinitPhysicalKey>) {
    let capture: Value = serde_json::from_str(include_str!(
        "../../../tests/fidelity/fixtures/native-keys-v1/chromium-windows.json"
    ))
    .unwrap();
    let mut checked = 0;
    for (group, rows) in capture["groups"].as_object().unwrap() {
        let mut held = HeldModifiers::default();
        for row in rows.as_array().unwrap() {
            let Some(key) = physical_key(row) else {
                continue;
            };
            for event in row["events"].as_array().unwrap() {
                let text = |index: usize| event[index].as_str().unwrap();
                let context = format!("{group} {row}");
                let location = location_of(text(2));
                let physical = physical(&key, location);
                assert_eq!(physical.code, text(2), "{context}");
                assert_eq!(physical.location as i64, event[4].as_i64().unwrap());
                let logical = logical(text(1));
                assert_eq!(key_text(&logical).as_deref(), Some(text(1)), "{context}");
                // The character on the key without modifiers, as the plain
                // group has it.
                let base = capture["groups"]["plain"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .find(|plain| plain["scan"] == row["scan"])
                    .and_then(|plain| plain["events"][0][1].as_str())
                    .map_or_else(|| logical.clone(), self::logical);
                assert_eq!(
                    i64::from(key_code_of(&logical, &base, &key, location, None)),
                    event[3].as_i64().unwrap(),
                    "{context}"
                );
                // The system's flags lag behind or run ahead of the key.
                let pressed = text(0) == "keydown";
                let around = match group.as_str() {
                    "shift" => Modifiers {
                        shift: true,
                        ..Modifiers::default()
                    },
                    "control" => Modifiers {
                        control: true,
                        ..Modifiers::default()
                    },
                    "alt" => Modifiers {
                        alt: true,
                        ..Modifiers::default()
                    },
                    _ => Modifiers::default(),
                };
                let flags = held.apply(Some(text(1)), &physical, pressed, around);
                assert_eq!(plain(flags), text(5), "{context}");
                checked += 1;
            }
        }
    }
    assert!(checked > 400, "{checked} events");
}

/// The key for a scan code as winit's Windows event loop identifies it.
#[cfg(target_os = "windows")]
#[test]
fn windows_keys_are_named_as_chromium_names_them() {
    check(|row| {
        let scan = row["scan"].as_u64().unwrap() as u32;
        Some(WinitPhysicalKey::from_scancode(scan))
    });
}

/// The same keys as winit's Linux event loops identify them. The capture is
/// Windows Chromium's, so this tests the names, not the kernel's key numbers.
#[cfg(target_os = "linux")]
#[test]
fn linux_keys_have_the_same_names() {
    let missing = std::cell::RefCell::new(std::collections::BTreeSet::new());
    check(|row| {
        let wanted = row["events"][0][2].as_str().unwrap();
        let key = (0..768)
            .map(WinitPhysicalKey::from_scancode)
            .find(|key| code(key) == wanted);
        if key.is_none() {
            missing.borrow_mut().insert(wanted.to_owned());
        }
        key
    });
    // winit does not identify these on Linux: their events have a `key` and
    // no `code` (a named gap).
    let unidentified = [
        "BrowserBack",
        "BrowserFavorites",
        "BrowserForward",
        "BrowserHome",
        "BrowserRefresh",
        "BrowserSearch",
        "BrowserStop",
        "LaunchApp1",
        "LaunchApp2",
        "LaunchMail",
        "MediaSelect",
    ];
    assert_eq!(missing.into_inner(), unidentified.map(str::to_owned).into());
}

/// With a US layout active, the layout's own virtual keys are Chromium's.
#[cfg(target_os = "windows")]
#[test]
fn the_layout_gives_chromiums_key_codes() {
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::GetKeyboardLayout;
    // SAFETY: reads the calling thread's keyboard layout.
    let layout = unsafe { GetKeyboardLayout(0) } as usize;
    if layout >> 16 != 0x0409 {
        eprintln!("skipped: the capture has a US keyboard, this system {layout:x}");
        return;
    }
    let capture: Value = serde_json::from_str(include_str!(
        "../../../tests/fidelity/fixtures/native-keys-v1/chromium-windows.json"
    ))
    .unwrap();
    for group in ["plain", "shift", "caps_lock"] {
        for row in capture["groups"][group].as_array().unwrap() {
            let event = &row["events"][0];
            let name = event[1].as_str().unwrap();
            if name.chars().count() != 1 || event[4] == 3 {
                continue;
            }
            let key = WinitPhysicalKey::from_scancode(row["scan"].as_u64().unwrap() as u32);
            assert_eq!(
                layout_key_code(&key).map(i64::from),
                event[3].as_i64(),
                "{group} {row}"
            );
        }
    }
}

#[test]
fn other_layouts_and_dead_keys_have_a_key_code() {
    let code = |logical: Key, base: Key, physical| {
        key_code_of(
            &logical,
            &base,
            &WinitPhysicalKey::Code(physical),
            WinitLocation::Standard,
            None,
        )
    };
    let character = |text: &str| Key::Character(text.into());
    // A French keyboard has A where a US one has Q, and digits on Shift.
    assert_eq!(code(character("a"), character("a"), KeyCode::KeyQ), 65);
    // A Russian one has no Latin letter to go by.
    assert_eq!(code(character("ф"), character("ф"), KeyCode::KeyA), 65);
    assert_eq!(
        code(
            Key::Dead(Some('\u{b4}')),
            Key::Dead(Some('\u{b4}')),
            KeyCode::Equal
        ),
        187
    );
    assert_eq!(key_text(&Key::Dead(None)).as_deref(), Some("Dead"));
    assert_eq!(
        key_text(&Key::Unidentified(winit::keyboard::NativeKey::Unidentified)),
        None
    );
}

#[test]
fn releasing_one_shift_keeps_the_flag_while_the_other_is_down() {
    let key = |code: &str| PhysicalKey {
        code: code.into(),
        location: KeyLocation::Standard,
    };
    let mut held = HeldModifiers::default();
    // The system's flags are those before each key, as X11 sends them.
    let none = Modifiers::default();
    let shift = Modifiers {
        shift: true,
        ..none
    };
    let mut apply =
        |code, pressed, before| held.apply(Some("Shift"), &key(code), pressed, before).shift;
    assert!(apply("ShiftLeft", true, none));
    assert!(apply("ShiftRight", true, shift));
    assert!(apply("ShiftLeft", false, shift));
    assert!(!apply("ShiftRight", false, shift));
    // Any other key leaves the flags alone.
    assert_eq!(held.apply(Some("a"), &key("KeyA"), true, shift), shift);
}
