//! What the DOM calls a native key: `KeyboardEvent.key`, `code`, `location`
//! and the legacy `keyCode`, from winit's logical and physical keys.
//!
//! The names are those of the UI Events `key` and `code` value lists, which
//! winit's variants are named after. `tests/fidelity/fixtures/native-keys-v1`
//! records them for pinned Chromium 147.

use crate::{KeyLocation, Modifiers, PhysicalKey};
use winit::keyboard::{
    Key, KeyCode, KeyLocation as WinitLocation, NamedKey, PhysicalKey as WinitPhysicalKey,
};
use winit::platform::modifier_supplement::KeyEventExtModifierSupplement;

/// Which key was pressed, wherever the layout puts its character.
pub(crate) fn physical(key: &WinitPhysicalKey, location: WinitLocation) -> PhysicalKey {
    PhysicalKey {
        code: code(key),
        location: match location {
            WinitLocation::Standard => KeyLocation::Standard,
            WinitLocation::Left => KeyLocation::Left,
            WinitLocation::Right => KeyLocation::Right,
            WinitLocation::Numpad => KeyLocation::Numpad,
        },
    }
}

/// `KeyboardEvent.code`; empty for a key the system does not identify.
fn code(key: &WinitPhysicalKey) -> String {
    match key {
        WinitPhysicalKey::Code(KeyCode::SuperLeft) => "MetaLeft".into(),
        WinitPhysicalKey::Code(KeyCode::SuperRight) => "MetaRight".into(),
        // winit names its variants after the `code` values.
        WinitPhysicalKey::Code(code) => format!("{code:?}"),
        WinitPhysicalKey::Unidentified(_) => String::new(),
    }
}

/// `KeyboardEvent.key` of a native key event. The system gives a key no
/// meaning while Alt is down on Windows; Chromium then names what it types
/// without Alt.
pub(crate) fn event_key_text(event: &winit::event::KeyEvent, shift: bool) -> Option<String> {
    key_text(&event.logical_key).or_else(|| {
        let text = key_text(&event.key_without_modifiers())?;
        Some(match single(&text) {
            Some(letter) if shift => letter.to_uppercase().collect(),
            _ => text,
        })
    })
}

/// `KeyboardEvent.key`: the character a key types, or the name of the key.
pub(crate) fn key_text(key: &Key) -> Option<String> {
    match key {
        Key::Character(value) => Some(value.to_string()),
        Key::Named(NamedKey::Space) => Some(" ".into()),
        Key::Named(NamedKey::Super) => Some("Meta".into()),
        // winit names its variants after the `key` values.
        Key::Named(name) => Some(format!("{name:?}")),
        // A dead key types nothing itself; the DOM names it "Dead", and the
        // key after it carries the composed character as its text.
        Key::Dead(_) => Some("Dead".into()),
        Key::Unidentified(_) => None,
    }
}

/// `KeyboardEvent.keyCode` of a native key event.
pub(crate) fn key_code(event: &winit::event::KeyEvent) -> i32 {
    #[cfg(target_os = "windows")]
    let layout = layout_key_code(&event.physical_key);
    #[cfg(not(target_os = "windows"))]
    let layout = None;
    key_code_of(
        &event.logical_key,
        &event.key_without_modifiers(),
        &event.physical_key,
        event.location,
        layout,
    )
}

/// The key code of a key: by its name; for the keypad's characters by the
/// key; and for other characters by the layout. Where the system does not
/// tell the layout's code, it follows from the character the key types
/// without modifiers, or the key's place on a US keyboard.
fn key_code_of(
    logical: &Key,
    base: &Key,
    physical: &WinitPhysicalKey,
    location: WinitLocation,
    layout: Option<i32>,
) -> i32 {
    if let Key::Named(name) = logical {
        if let Some(code) = named_key_code(*name, location) {
            return code;
        }
    }
    let us = us_key_code(physical);
    if location == WinitLocation::Numpad {
        return us;
    }
    if let Some(code) = layout {
        return code;
    }
    match base {
        // The key beside the left Shift of ISO keyboards has its own code,
        // whatever it types.
        Key::Character(value) if us != 226 => {
            single(value).and_then(character_key_code).unwrap_or(us)
        }
        _ => us,
    }
}

fn single(value: &str) -> Option<char> {
    let mut characters = value.chars();
    characters.next().filter(|_| characters.next().is_none())
}

fn named_key_code(name: NamedKey, location: WinitLocation) -> Option<i32> {
    let right = location == WinitLocation::Right;
    Some(match name {
        NamedKey::Backspace => 8,
        NamedKey::Tab => 9,
        NamedKey::Clear => 12,
        NamedKey::Enter => 13,
        NamedKey::Shift => 16,
        NamedKey::Control => 17,
        NamedKey::Alt | NamedKey::AltGraph => 18,
        NamedKey::Pause => 19,
        NamedKey::CapsLock => 20,
        NamedKey::Escape => 27,
        NamedKey::Space => 32,
        NamedKey::PageUp => 33,
        NamedKey::PageDown => 34,
        NamedKey::End => 35,
        NamedKey::Home => 36,
        NamedKey::ArrowLeft => 37,
        NamedKey::ArrowUp => 38,
        NamedKey::ArrowRight => 39,
        NamedKey::ArrowDown => 40,
        NamedKey::PrintScreen => 44,
        NamedKey::Insert => 45,
        NamedKey::Delete => 46,
        NamedKey::Super | NamedKey::Meta if right => 92,
        NamedKey::Super | NamedKey::Meta => 91,
        NamedKey::ContextMenu => 93,
        NamedKey::NumLock => 144,
        NamedKey::ScrollLock => 145,
        NamedKey::BrowserBack => 166,
        NamedKey::BrowserForward => 167,
        NamedKey::BrowserRefresh => 168,
        NamedKey::BrowserStop => 169,
        NamedKey::BrowserSearch => 170,
        NamedKey::BrowserFavorites => 171,
        NamedKey::BrowserHome => 172,
        NamedKey::AudioVolumeMute => 173,
        NamedKey::AudioVolumeDown => 174,
        NamedKey::AudioVolumeUp => 175,
        NamedKey::MediaTrackNext => 176,
        NamedKey::MediaTrackPrevious => 177,
        NamedKey::MediaStop => 178,
        NamedKey::MediaPlayPause => 179,
        NamedKey::LaunchMail => 180,
        NamedKey::LaunchMediaPlayer => 181,
        NamedKey::LaunchApplication1 => 182,
        NamedKey::LaunchApplication2 => 183,
        // UI Events, "legacy keyCode": the input method took the key.
        NamedKey::Process => 229,
        _ => return function_key_code(&format!("{name:?}")),
    })
}

/// F1 to F24 are 112 to 135.
fn function_key_code(name: &str) -> Option<i32> {
    let number: i32 = name.strip_prefix('F')?.parse().ok()?;
    (1..=24).contains(&number).then_some(111 + number)
}

/// The code of the key that types `character` without modifiers.
fn character_key_code(character: char) -> Option<i32> {
    Some(match character {
        character if character.is_ascii_alphanumeric() => character.to_ascii_uppercase() as i32,
        ';' => 186,
        '=' => 187,
        ',' => 188,
        '-' => 189,
        '.' => 190,
        '/' => 191,
        '`' => 192,
        '[' => 219,
        '\\' => 220,
        ']' => 221,
        '\'' => 222,
        _ => return None,
    })
}

/// The code of the key in this place on a US keyboard, or 0.
fn us_key_code(key: &WinitPhysicalKey) -> i32 {
    let WinitPhysicalKey::Code(code) = key else {
        return 0;
    };
    match code {
        KeyCode::Semicolon => 186,
        KeyCode::Equal => 187,
        KeyCode::Comma => 188,
        KeyCode::Minus => 189,
        KeyCode::Period => 190,
        KeyCode::Slash => 191,
        KeyCode::Backquote => 192,
        KeyCode::BracketLeft => 219,
        KeyCode::Backslash => 220,
        KeyCode::BracketRight => 221,
        KeyCode::Quote => 222,
        KeyCode::IntlBackslash => 226,
        KeyCode::NumpadMultiply => 106,
        KeyCode::NumpadAdd => 107,
        KeyCode::NumpadSubtract => 109,
        KeyCode::NumpadDecimal => 110,
        KeyCode::NumpadDivide => 111,
        code => {
            let name = format!("{code:?}");
            let number = |prefix, first| {
                let rest: &str = name.strip_prefix(prefix)?;
                single(rest)
                    .filter(char::is_ascii_alphanumeric)
                    .map(|character| character as i32 - first)
            };
            number("Key", 0)
                .or_else(|| number("Digit", 0))
                .or_else(|| number("Numpad", '0' as i32 - 96))
                .unwrap_or(0)
        }
    }
}

/// The virtual key the active keyboard layout gives this key.
#[cfg(target_os = "windows")]
fn layout_key_code(key: &WinitPhysicalKey) -> Option<i32> {
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
        GetKeyboardLayout, MapVirtualKeyExW, MAPVK_VSC_TO_VK_EX,
    };
    use winit::platform::scancode::PhysicalKeyExtScancode;
    let scan = key.to_scancode()?;
    // SAFETY: both calls take plain values and only read the calling
    // thread's keyboard layout.
    let code = unsafe { MapVirtualKeyExW(scan, MAPVK_VSC_TO_VK_EX, GetKeyboardLayout(0)) };
    i32::try_from(code).ok().filter(|code| *code != 0)
}

/// The modifier keys held down, by `code`. An event's flags include the key
/// it is about: the `keydown` of Shift has `shiftKey` set and its `keyup`
/// does not, while the system reports the change before the key on one
/// platform and after it on another.
#[derive(Debug, Default)]
pub(crate) struct HeldModifiers(Vec<String>);

impl HeldModifiers {
    /// Note `key` going down or up, and return `modifiers` as they are after
    /// it. `name` is its DOM key name.
    pub(crate) fn apply(
        &mut self,
        name: Option<&str>,
        key: &PhysicalKey,
        pressed: bool,
        mut modifiers: Modifiers,
    ) -> Modifiers {
        let flag: fn(&mut Modifiers) -> &mut bool = match name {
            Some("Shift") => |modifiers| &mut modifiers.shift,
            Some("Control") => |modifiers| &mut modifiers.control,
            Some("Alt") => |modifiers| &mut modifiers.alt,
            Some("Meta") => |modifiers| &mut modifiers.meta,
            _ => return modifiers,
        };
        self.0.retain(|held| *held != key.code);
        // The key's twin on the other side, such as "ShiftRight".
        let side = |code: &str| {
            code.trim_end_matches("Left")
                .trim_end_matches("Right")
                .to_owned()
        };
        let twin = self.0.iter().any(|held| side(held) == side(&key.code));
        *flag(&mut modifiers) = pressed || twin;
        if pressed {
            self.0.push(key.code.clone());
        }
        modifiers
    }

    /// The window lost the keyboard, so it will not see the keys go up.
    pub(crate) fn clear(&mut self) {
        self.0.clear();
    }
}

#[cfg(test)]
#[path = "key_names_tests.rs"]
mod tests;
